//! Control de tareas largas: pausa, reanudación y cancelación desde otro hilo.

use crate::{Error, Resultado};
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

/// Señales compartidas entre la tarea y quien la controla (la interfaz).
#[derive(Debug, Default)]
pub struct Control {
    cancelado: AtomicBool,
    pausado: Mutex<bool>,
    cambio: Condvar,
}

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pausar(&self) {
        *self.pausado.lock() = true;
    }

    pub fn reanudar(&self) {
        *self.pausado.lock() = false;
        self.cambio.notify_all();
    }

    pub fn cancelar(&self) {
        self.cancelado.store(true, Ordering::Relaxed);
        // Despierta a una tarea pausada para que vea la cancelación.
        self.reanudar();
    }

    pub fn cancelado(&self) -> bool {
        self.cancelado.load(Ordering::Relaxed)
    }

    pub fn pausado(&self) -> bool {
        *self.pausado.lock()
    }

    /// Punto de control: espera mientras esté en pausa y devuelve `Err(Cancelado)` si se canceló.
    pub fn punto(&self) -> Resultado<()> {
        let mut p = self.pausado.lock();
        while *p && !self.cancelado() {
            self.cambio.wait(&mut p);
        }
        if self.cancelado() {
            Err(Error::Cancelado)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn pausa_y_cancela() {
        let c = Arc::new(Control::new());
        assert!(c.punto().is_ok());
        c.pausar();
        let c2 = c.clone();
        let h = std::thread::spawn(move || c2.punto());
        std::thread::sleep(Duration::from_millis(30));
        assert!(!h.is_finished(), "debe esperar mientras está en pausa");
        c.cancelar();
        assert!(matches!(h.join().unwrap(), Err(Error::Cancelado)));
    }
}
