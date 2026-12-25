//! Runs the engine's work from the app's own loop, for apps whose interface has no executor.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Wake, Waker};

/// Lo que despertó desde el último tick; se puede despertar desde cualquier hilo.
struct Aviso(AtomicBool);

impl Wake for Aviso {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Release);
    }
}

struct Tarea {
    futuro: Pin<Box<dyn Future<Output = ()>>>,
    aviso: Arc<Aviso>,
}

/// Tasks that advance only when the app calls `tick`, on the thread that owns the window.
#[derive(Default)]
pub struct Tasks(RefCell<Vec<Tarea>>);

impl Tasks {
    /// Adds a task; it starts on the next tick. A task may add others.
    pub fn spawn(&self, task: impl Future<Output = ()> + 'static) {
        self.0.borrow_mut().push(Tarea {
            futuro: Box::pin(task),
            aviso: Arc::new(Aviso(AtomicBool::new(true))),
        });
    }

    /// Advances once each task that has something new, without blocking, and returns how many are left.
    pub fn tick(&self) -> usize {
        // La lista sale del RefCell mientras corren: una tarea puede llamar a spawn.
        let mut tareas = self.0.take();
        tareas.retain_mut(|t| {
            if !t.aviso.0.swap(false, Ordering::Acquire) {
                return true;
            }
            let waker = Waker::from(t.aviso.clone());
            t.futuro
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        });
        let mut nuevas = self.0.borrow_mut();
        tareas.append(&mut nuevas);
        *nuevas = tareas;
        nuevas.len()
    }
}
