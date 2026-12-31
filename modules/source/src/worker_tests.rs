#![allow(non_snake_case)]

use super::*;
use crate::keychain::keychain_tests::TestKeychain;

#[test]
fn next____calculated_values____answers_have_the_numbers_of_the_questions() {
    let (wake, woken) = mpsc::channel();
    let keychain = Arc::new(TestKeychain::default());
    let live = Arc::default();
    let worker = Worker::new(&Settings::default(), None, keychain, live, move || {
        let _ = wake.send(());
    });
    let request = ValuesRequest {
        tags: vec!["Line 1/Tank/Level".to_owned(), "Missing".to_owned()],
        from: 1_600_000_000_000_000,
        to: 1_600_000_060_000_000,
        points: 10,
    };

    worker.ask(7, Subject::Tags);
    worker.ask(9, Subject::Values(request));
    woken.recv().unwrap();
    woken.recv().unwrap();

    let Ok(Some(News::Answer(7, Ok(tags)))) = worker.next() else {
        panic!("the first answer is missing");
    };
    let Ok(Some(News::Answer(9, Ok(values)))) = worker.next() else {
        panic!("the second answer is missing");
    };
    assert_eq!(worker.next(), Ok(None));
    assert!(TagList::decode(&tags).unwrap().tags.len() > 10);
    let values = Values::decode(&values).unwrap();
    assert!(values.series[0].is_some() && values.series[1].is_none());
    // The thread ends, and wakes a last time.
    drop(worker);
    assert!(woken.recv().is_ok() && woken.recv().is_err());
}

/// Otherwise the module would look too early, and never hear of the panic.
#[test]
fn drop____outlet____is_closed_before_it_wakes() {
    let (sender, news) = mpsc::channel();
    let (wake, woken) = mpsc::channel();
    let outlet = Outlet {
        news: Some(sender),
        live: Arc::default(),
        wake: Box::new(move || {
            let _ = wake.send(news.try_recv().unwrap_err());
        }),
    };

    drop(outlet);

    assert_eq!(woken.recv(), Ok(TryRecvError::Disconnected));
}

#[test]
fn to_string____no_connection____is_a_sentence() {
    let missing = |tries_again| Connection::Missing {
        reason: "no connection to the database: refused".to_owned(),
        tries_again,
    };

    let text = missing(true).to_string();
    assert_eq!(
        text,
        "No connection to the database: refused. Trying again."
    );
    let text = missing(false).to_string();
    assert_eq!(text, "No connection to the database: refused.");
    let problem = Some("it is locked".to_owned());
    let text = Connection::Connected { problem }.to_string();
    assert!(text.ends_with("could not be kept: it is locked."), "{text}");
}
