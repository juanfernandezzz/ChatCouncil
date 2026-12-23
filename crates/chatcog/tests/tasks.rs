//! Tasks and the shared clock, without pages.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use chatcog::{Error, Tasks, channel, shutdown, sleep};

/// Ticks like an app loop, one frame every few milliseconds, until nothing is left.
fn run(tasks: &Tasks) {
    let limit = Instant::now() + Duration::from_secs(10);
    while tasks.tick() > 0 {
        assert!(Instant::now() < limit, "the tasks did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn seven_tasks_woken_from_another_thread_finish_with_ticks() {
    let tasks = Tasks::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut senders = Vec::new();
    for n in 0..7 {
        let (sender, reply) = channel::<i32>();
        senders.push((n, sender));
        let seen = seen.clone();
        tasks.spawn(async move {
            let n = reply.await.unwrap();
            seen.borrow_mut().push(n);
        });
    }
    assert_eq!(tasks.tick(), 7);
    let other = std::thread::spawn(move || {
        for (n, sender) in senders {
            std::thread::sleep(Duration::from_millis(5));
            sender.send(n);
        }
    });
    run(&tasks);
    other.join().unwrap();
    let mut seen = seen.take();
    seen.sort();
    assert_eq!(seen, (0..7).collect::<Vec<_>>());
}

#[test]
fn a_sleeping_task_is_not_polled() {
    let tasks = Tasks::default();
    let polls = Rc::new(Cell::new(0));
    let (sender, reply) = channel::<()>();
    let count = polls.clone();
    tasks.spawn(async move {
        let mut reply = std::pin::pin!(reply);
        std::future::poll_fn(|cx| {
            count.set(count.get() + 1);
            reply.as_mut().poll(cx)
        })
        .await
        .unwrap();
    });
    for _ in 0..50 {
        assert_eq!(tasks.tick(), 1);
    }
    assert_eq!(polls.get(), 1);
    sender.send(());
    assert_eq!(tasks.tick(), 0);
    assert_eq!(polls.get(), 2);
}

#[test]
fn a_task_can_spawn_another() {
    let tasks = Rc::new(Tasks::default());
    let done = Rc::new(Cell::new(false));
    let (inner, flag) = (tasks.clone(), done.clone());
    tasks.spawn(async move { inner.spawn(async move { flag.set(true) }) });
    assert_eq!(tasks.tick(), 1, "the new one waits for the next tick");
    assert_eq!(tasks.tick(), 0);
    assert!(done.get());
}

/// The only test here that uses the shared clock: shutdown ends every wait of the process.
#[test]
fn shutdown_ends_the_waits_and_the_clock_starts_again() {
    let tasks = Tasks::default();
    let result = Rc::new(RefCell::new(None));
    let out = result.clone();
    tasks.spawn(async move { *out.borrow_mut() = Some(sleep(Duration::from_secs(3600)).await) });
    assert_eq!(tasks.tick(), 1);
    shutdown();
    assert_eq!(tasks.tick(), 0);
    assert_eq!(result.take(), Some(Err(Error::Dropped)));
    shutdown();

    let out = result.clone();
    tasks.spawn(async move { *out.borrow_mut() = Some(sleep(Duration::from_millis(20)).await) });
    run(&tasks);
    assert_eq!(result.take(), Some(Ok(())));
}
