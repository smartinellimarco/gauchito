use std::cell::RefCell;

#[derive(Default)]
pub(crate) struct Clipboard(RefCell<Option<arboard::Clipboard>>);

impl Clipboard {
    pub(crate) fn get(&self) -> Result<String, String> {
        self.with(|clipboard| clipboard.get_text())
    }

    pub(crate) fn set(&self, text: String) -> Result<(), String> {
        self.with(|clipboard| clipboard.set_text(text))
    }

    fn with<T>(&self, ask: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
        let mut kept = self.0.borrow_mut();

        if kept.is_none() {
            *kept = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }

        let clipboard = kept.as_mut().expect("just made");

        ask(clipboard).map_err(|e| e.to_string())
    }
}
