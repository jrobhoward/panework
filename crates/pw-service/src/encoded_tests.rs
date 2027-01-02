#![allow(non_snake_case)]

use std::thread;

use super::*;

#[test]
fn encoded____read_on_another_thread____is_the_message() {
    let encoded = Encoded::new(&vec![1_u32, 300]).unwrap();
    let copy = encoded.clone();

    let read = thread::spawn(move || copy.decode()).join().unwrap();

    assert_eq!(read, Ok(vec![1, 300]));
    assert_eq!(encoded.into_bytes(), [2, 1, 0xac, 2]);
}

#[test]
fn encoded____something_else____is_refused_when_it_is_read() {
    let encoded = Encoded::<bool>::from_bytes(vec![7]);

    assert_eq!(encoded.decode(), Err(MessageError::Unreadable));
}
