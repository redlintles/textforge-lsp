//! The LSP server: document storage and request routing.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use tower_lsp_server::{Client, LanguageServer, jsonrpc::Result, ls_types::*};

use crate::{
    catalog::CATALOG,
    document::Document,
    features::{self, ClientCaps},
    position::Encoding,
};

pub struct Backend {
    client: Client,
    docs: RwLock<HashMap<Uri, Arc<Document>>>,
    caps: RwLock<ClientCaps>,
}

impl Backend {
    pub fn new(client: Client) -> Self {
        Backend {
            client,
            docs: RwLock::default(),
            caps: RwLock::default(),
        }
    }

    fn caps(&self) -> ClientCaps {
        *self.caps.read().unwrap()
    }

    fn doc(&self, uri: &Uri) -> Option<Arc<Document>> {
        self.docs.read().unwrap().get(uri).cloned()
    }

    async fn update(&self, uri: Uri, text: String, version: Option<i32>) {
        let enc = self.caps().encoding;
        let Some((doc, diagnostics)) = safe(|| {
            let doc = Arc::new(Document::new(text));
            let diagnostics = features::diagnostics(&doc, enc);
            (doc, diagnostics)
        }) else {
            return;
        };
        self.docs.write().unwrap().insert(uri.clone(), doc);
        self.client
            .publish_diagnostics(uri, diagnostics, version)
            .await;
    }
}

/// Runs editor logic so that a bug can never take the server down: a panic
/// becomes "no answer" for that one request.
fn safe<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

fn negotiate(params: &InitializeParams) -> ClientCaps {
    let encoding = params
        .capabilities
        .general
        .as_ref()
        .and_then(|g| g.position_encodings.as_ref())
        .filter(|e| e.contains(&PositionEncodingKind::UTF8))
        .map(|_| Encoding::Utf8)
        .unwrap_or(Encoding::Utf16);
    let snippets = params
        .capabilities
        .text_document
        .as_ref()
        .and_then(|t| t.completion.as_ref())
        .and_then(|c| c.completion_item.as_ref())
        .and_then(|i| i.snippet_support)
        .unwrap_or(false);
    ClientCaps { encoding, snippets }
}

impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        let caps = negotiate(&params);
        *self.caps.write().unwrap() = caps;
        Ok(InitializeResult {
            server_info: Some(ServerInfo {
                name: "textforge-lsp".into(),
                version: Some(format!(
                    "{} (textforge {})",
                    env!("CARGO_PKG_VERSION"),
                    CATALOG.textforge_version
                )),
            }),
            capabilities: ServerCapabilities {
                position_encoding: Some(match caps.encoding {
                    Encoding::Utf8 => PositionEncodingKind::UTF8,
                    Encoding::Utf16 => PositionEncodingKind::UTF16,
                }),
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some([" ", "{", "[", "/", "\\"].map(String::from).to_vec()),
                    ..Default::default()
                }),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec![" ".into()]),
                    retrigger_characters: Some(vec![" ".into()]),
                    ..Default::default()
                }),
                definition_provider: Some(OneOf::Left(true)),
                references_provider: Some(OneOf::Left(true)),
                document_highlight_provider: Some(OneOf::Left(true)),
                document_symbol_provider: Some(OneOf::Left(true)),
                document_formatting_provider: Some(OneOf::Left(true)),
                rename_provider: Some(OneOf::Right(RenameOptions {
                    prepare_provider: Some(true),
                    work_done_progress_options: Default::default(),
                })),
                code_action_provider: Some(CodeActionProviderCapability::Options(
                    CodeActionOptions {
                        code_action_kinds: Some(vec![CodeActionKind::QUICKFIX]),
                        ..Default::default()
                    },
                )),
                semantic_tokens_provider: Some(
                    SemanticTokensServerCapabilities::SemanticTokensOptions(
                        SemanticTokensOptions {
                            legend: SemanticTokensLegend {
                                token_types: features::TOKEN_TYPES.to_vec(),
                                token_modifiers: features::TOKEN_MODIFIERS.to_vec(),
                            },
                            full: Some(SemanticTokensFullOptions::Bool(true)),
                            range: None,
                            ..Default::default()
                        },
                    ),
                ),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client
            .log_message(
                MessageType::INFO,
                format!(
                    "textforge-lsp {} ready ({} instructions)",
                    env!("CARGO_PKG_VERSION"),
                    CATALOG.instructions.len()
                ),
            )
            .await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, p: DidOpenTextDocumentParams) {
        self.update(
            p.text_document.uri,
            p.text_document.text,
            Some(p.text_document.version),
        )
        .await;
    }

    async fn did_change(&self, p: DidChangeTextDocumentParams) {
        // Full sync: the last change holds the whole text.
        if let Some(change) = p.content_changes.into_iter().last() {
            self.update(
                p.text_document.uri,
                change.text,
                Some(p.text_document.version),
            )
            .await;
        }
    }

    async fn did_close(&self, p: DidCloseTextDocumentParams) {
        self.docs.write().unwrap().remove(&p.text_document.uri);
        self.client
            .publish_diagnostics(p.text_document.uri, vec![], None)
            .await;
    }

    async fn completion(&self, p: CompletionParams) -> Result<Option<CompletionResponse>> {
        let uri = p.text_document_position.text_document.uri;
        let Some(doc) = self.doc(&uri) else {
            return Ok(None);
        };
        let path = uri.to_file_path();
        let items = safe(|| {
            features::completion(
                &doc,
                path.as_deref(),
                p.text_document_position.position,
                self.caps(),
            )
        })
        .unwrap_or_default();
        Ok((!items.is_empty()).then_some(CompletionResponse::Array(items)))
    }

    async fn hover(&self, p: HoverParams) -> Result<Option<Hover>> {
        let tdp = p.text_document_position_params;
        Ok(self.doc(&tdp.text_document.uri).and_then(|d| {
            safe(|| features::hover(&d, tdp.position, self.caps().encoding)).flatten()
        }))
    }

    async fn signature_help(&self, p: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        let tdp = p.text_document_position_params;
        Ok(self.doc(&tdp.text_document.uri).and_then(|d| {
            safe(|| features::signature_help(&d, tdp.position, self.caps().encoding)).flatten()
        }))
    }

    async fn goto_definition(
        &self,
        p: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let tdp = p.text_document_position_params;
        let uri = tdp.text_document.uri;
        let Some(doc) = self.doc(&uri) else {
            return Ok(None);
        };
        let Some((_, ranges)) =
            safe(|| features::occurrences(&doc, tdp.position, self.caps().encoding, true, false))
                .flatten()
        else {
            return Ok(None);
        };
        let locations: Vec<Location> = ranges
            .into_iter()
            .map(|range| Location {
                uri: uri.clone(),
                range,
            })
            .collect();
        Ok((!locations.is_empty()).then_some(GotoDefinitionResponse::Array(locations)))
    }

    async fn references(&self, p: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let tdp = p.text_document_position;
        let uri = tdp.text_document.uri;
        let Some(doc) = self.doc(&uri) else {
            return Ok(None);
        };
        let include = p.context.include_declaration;
        Ok(
            safe(|| features::occurrences(&doc, tdp.position, self.caps().encoding, include, true))
                .flatten()
                .map(|(_, ranges)| {
                    ranges
                        .into_iter()
                        .map(|range| Location {
                            uri: uri.clone(),
                            range,
                        })
                        .collect()
                }),
        )
    }

    async fn document_highlight(
        &self,
        p: DocumentHighlightParams,
    ) -> Result<Option<Vec<DocumentHighlight>>> {
        let tdp = p.text_document_position_params;
        let Some(doc) = self.doc(&tdp.text_document.uri) else {
            return Ok(None);
        };
        Ok(
            safe(|| features::occurrences(&doc, tdp.position, self.caps().encoding, true, true))
                .flatten()
                .map(|(_, ranges)| {
                    ranges
                        .into_iter()
                        .map(|range| DocumentHighlight { range, kind: None })
                        .collect()
                }),
        )
    }

    async fn prepare_rename(
        &self,
        p: TextDocumentPositionParams,
    ) -> Result<Option<PrepareRenameResponse>> {
        let Some(doc) = self.doc(&p.text_document.uri) else {
            return Ok(None);
        };
        let enc = self.caps().encoding;
        let line_no = p.position.line as usize;
        let Some(line) = doc.lines.get(line_no) else {
            return Ok(None);
        };
        Ok(doc
            .name_at(line_no, enc.offset(line, p.position.character))
            .filter(|(_, name, ..)| !crate::document::is_builtin(name))
            .map(|(_, _, s, e)| PrepareRenameResponse::Range(enc.range(line_no, line, s, e))))
    }

    async fn rename(&self, p: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let tdp = p.text_document_position;
        let uri = tdp.text_document.uri;
        let Some(doc) = self.doc(&uri) else {
            return Ok(None);
        };
        if !crate::document::is_identifier(&p.new_name) {
            return Err(tower_lsp_server::jsonrpc::Error::invalid_params(
                "a name is letters, digits and `_`, not starting with a digit",
            ));
        }
        let Some((name, ranges)) =
            safe(|| features::occurrences(&doc, tdp.position, self.caps().encoding, true, true))
                .flatten()
        else {
            return Ok(None);
        };
        if crate::document::is_builtin(&name) {
            return Ok(None);
        }
        let edits = ranges
            .into_iter()
            .map(|range| TextEdit {
                range,
                new_text: p.new_name.clone(),
            })
            .collect();
        Ok(Some(WorkspaceEdit {
            changes: Some([(uri, edits)].into_iter().collect()),
            ..Default::default()
        }))
    }

    async fn document_symbol(
        &self,
        p: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        Ok(self.doc(&p.text_document.uri).and_then(|d| {
            safe(|| {
                DocumentSymbolResponse::Nested(features::document_symbols(&d, self.caps().encoding))
            })
        }))
    }

    async fn formatting(&self, p: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        Ok(self
            .doc(&p.text_document.uri)
            .and_then(|d| safe(|| features::format(&d, self.caps().encoding))))
    }

    async fn code_action(&self, p: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let actions = features::code_actions(&p.text_document.uri, &p.context.diagnostics);
        Ok((!actions.is_empty()).then_some(actions))
    }

    async fn semantic_tokens_full(
        &self,
        p: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        Ok(self.doc(&p.text_document.uri).and_then(|d| {
            safe(|| {
                SemanticTokensResult::Tokens(SemanticTokens {
                    result_id: None,
                    data: features::semantic_tokens(&d, self.caps().encoding),
                })
            })
        }))
    }
}
