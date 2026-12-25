//! The engine inside a library that a program in another language loads: `start` with a window of the program, `tick`
//! once per frame from the thread that owns the window, `yes` when the person confirms, and `stop` before unloading.
//! It only opens the test page of this folder, never a provider.

#[cfg(windows)]
mod library {
    use std::cell::{Cell, RefCell};
    use std::num::NonZeroIsize;
    use std::rc::Rc;
    use std::time::Duration;

    use chatcog::raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };
    use chatcog::{
        Browser, BrowserOptions, Chat, Gateway, PendingSend, SendOutcome, Tasks, Text, shutdown,
    };

    const FAILED: i32 = -1;
    const LOADING: i32 = 0;
    const LOADED: i32 = 1;
    const PASTED: i32 = 2;
    const SENT: i32 = 3;

    const ID: &str = "library";
    const SPECS: &str = r##"{"specs":{"library":{"composer":{"selector":"#compositor","kind":"textarea"},"escritura":"insertText","submit":{"kind":"click","selector":"#enviar"},"assistantMessage":{"selector":".respuesta","pick":"last"},"userMessage":{"selector":".usuario"},"completion":{"kind":"quiescence","quiescenceMs":1500},"newConversationUrl":"https://chatcog.test/turnos.html","version":1}}}"##;
    const PAGES: [(&str, &str); 2] = [
        ("turnos.html", include_str!("../tests/pages/turnos.html")),
        ("popup.html", include_str!("../tests/pages/popup.html")),
    ];

    /// What lives between `start` and `stop`.
    struct App {
        tasks: Tasks,
        web: Gateway,
        state: Rc<Cell<i32>>,
        pending: Rc<RefCell<Option<PendingSend>>>,
    }

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    }

    /// The program's window, by its number.
    struct Window(NonZeroIsize);

    impl HasWindowHandle for Window {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let window = RawWindowHandle::Win32(Win32WindowHandle::new(self.0));
            // SAFETY: the program keeps its window alive until it calls stop.
            Ok(unsafe { WindowHandle::borrow_raw(window) })
        }
    }

    fn open(window: isize) -> Result<App, Box<dyn std::error::Error>> {
        let window = Window(NonZeroIsize::new(window).ok_or("no window")?);
        let folder = std::env::temp_dir().join(format!("chatcog-library-{}", std::process::id()));
        let pages = folder.join("pages");
        std::fs::create_dir_all(&pages)?;
        for (name, text) in PAGES {
            std::fs::write(pages.join(name), text)?;
        }
        let browser = Browser::new(BrowserOptions {
            data: folder.join("browser"),
            popup_title: "chatcog".into(),
            app_keys: Vec::new(),
            test_pages: Some(pages),
        });
        let app = App {
            tasks: Tasks::default(),
            web: Gateway::new(SPECS),
            state: Rc::new(Cell::new(LOADING)),
            pending: Rc::default(),
        };
        let loaded = app
            .web
            .open(&browser, &window, ID, ID, (0.0, 0.0, 600.0, 400.0))?;
        let (web, state, pending) = (app.web.clone(), app.state.clone(), app.pending.clone());
        app.tasks.spawn(async move {
            let work = async {
                loaded.await?;
                state.set(LOADED);
                let panel = web.panel(ID).ok_or("no panel")?;
                panel
                    .run_script("window.open('popup.html', '_blank', 'width=480,height=560'); 'ok'")
                    .await?;
                let texts = [(ID.to_string(), Text::from("hello from a library"))];
                let pasted = web.paste(&texts, Duration::from_secs(30)).await.remove(0).1;
                pasted.map_err(|e| format!("{e:?}"))?;
                *pending.borrow_mut() = Some(web.prepare_send(&[ID.into()], Chat::New).await);
                Ok::<(), Box<dyn std::error::Error>>(())
            };
            match work.await {
                Ok(()) => state.set(PASTED),
                Err(e) => fail(&state, &e.to_string()),
            }
        });
        Ok(app)
    }

    fn fail(state: &Cell<i32>, why: &str) {
        eprintln!("library: {why}");
        state.set(FAILED);
    }

    /// Opens the page inside the program's window and pastes a text; 0 if it started and -1 if not.
    #[unsafe(no_mangle)]
    pub extern "C" fn start(window: isize) -> i32 {
        match open(window) {
            Ok(app) => {
                APP.set(Some(app));
                LOADING
            }
            Err(e) => {
                eprintln!("library: {e}");
                FAILED
            }
        }
    }

    /// Moves the work forward without waiting and says how far it is: 0 loading, 1 loaded, 2 pasted and waiting for
    /// the person, 3 sent, -1 failed.
    #[unsafe(no_mangle)]
    pub extern "C" fn tick() -> i32 {
        APP.with_borrow(|app| {
            app.as_ref().map_or(FAILED, |app| {
                app.tasks.tick();
                app.state.get()
            })
        })
    }

    /// The person said yes: sends what was pasted, once.
    #[unsafe(no_mangle)]
    pub extern "C" fn yes() {
        APP.with_borrow(|app| {
            let Some(app) = app else { return };
            let Some(pending) = app.pending.take() else {
                return;
            };
            let state = app.state.clone();
            app.tasks.spawn(async move {
                match pending.confirmed_by_person().await.pop() {
                    Some((_, SendOutcome::Sent { .. })) => state.set(SENT),
                    other => fail(&state, &format!("{other:?}")),
                }
            });
        });
    }

    /// Closes everything; after this the library can be unloaded.
    #[unsafe(no_mangle)]
    pub extern "C" fn stop() {
        drop(APP.take());
        shutdown();
    }
}
