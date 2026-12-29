use tokio::sync::watch;

#[derive(Debug, Clone)]
pub struct Stop(watch::Sender<bool>);

impl Default for Stop {
    fn default() -> Self {
        Self(watch::Sender::new(false))
    }
}

impl Stop {
    pub fn press(&self) {
        self.0.send_replace(true);
    }

    pub fn is_pressed(&self) -> bool {
        *self.0.borrow()
    }

    pub async fn pressed(&self) {
        let _ = self.0.subscribe().wait_for(|pressed| *pressed).await;
    }
}
