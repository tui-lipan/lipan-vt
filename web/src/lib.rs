//! Text-only browser host. The engine remains independent of JavaScript.
#![forbid(unsafe_code)]

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Terminal(lipan_vt::Terminal);

fn dimensions(rows: u32, columns: u32) -> Result<(u16, u16), JsError> {
    if !(1..=256).contains(&rows) || !(1..=512).contains(&columns) {
        return Err(JsError::new("Expected 1–256 rows and 1–512 columns"));
    }
    Ok((rows as u16, columns as u16))
}

#[wasm_bindgen]
impl Terminal {
    /// Keep only the live screen, with no scrollback.
    #[wasm_bindgen(constructor)]
    pub fn new(rows: u32, columns: u32) -> Result<Terminal, JsError> {
        let (rows, columns) = dimensions(rows, columns)?;
        Ok(Self(lipan_vt::Terminal::new(rows, columns, 0)))
    }

    /// Accept an arbitrary byte chunk and return any response bytes in order.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut replies = Vec::new();
        self.0
            .feed_with(bytes, |part| replies.extend_from_slice(part));
        drop(self.0.drain_clipboard_events());
        replies
    }

    /// End an outstanding synchronized update after the host's deadline.
    #[wasm_bindgen(js_name = flushSync)]
    pub fn flush_sync(&mut self) -> Vec<u8> {
        let mut replies = Vec::new();
        self.0.flush_sync(|part| replies.extend_from_slice(part));
        drop(self.0.drain_clipboard_events());
        replies
    }

    pub fn screen(&self) -> String {
        self.0.text()
    }

    pub fn resize(&mut self, rows: u32, columns: u32) -> Result<(), JsError> {
        let (rows, columns) = dimensions(rows, columns)?;
        self.0.resize(rows, columns);
        Ok(())
    }
}
