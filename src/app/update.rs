use super::Fenlune;

impl Fenlune {
    pub(crate) fn enable_updates(mut self) -> Self {
        self.preferences.enable_updates();
        self
    }

    pub(crate) fn start_pending_update(&mut self) -> Result<(), String> {
        self.preferences.install_on_exit()
    }
}
