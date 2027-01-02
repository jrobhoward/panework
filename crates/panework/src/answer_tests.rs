#![allow(non_snake_case)]

use super::*;

fn answer(result: Result<Vec<u8>, ServiceError>) -> Answer {
    Answer::new(7, result)
}

#[test]
fn to____request_it_belongs_to____has_the_type_of_that() {
    let yes = answer(Ok(b"yes".to_vec()));

    assert_eq!(yes.to(RequestId::new(7)), Some(Ok("yes".to_owned())));
    assert_eq!(yes.to(RequestId::<String>::new(8)), None);
}

#[test]
fn to____refused_or_unreadable____is_an_error() {
    let refused = ServiceError::new("no");
    let asked = RequestId::<bool>::new(7);

    assert_eq!(
        answer(Err(refused.clone())).to(asked),
        Some(Err(refused.clone()))
    );
    assert_eq!(
        answer(Err(refused.clone())).encoded_to(asked),
        Some(Err(refused))
    );
    let unreadable = ServiceError::new("the data can't be read");
    assert_eq!(answer(Ok(vec![7])).to(asked), Some(Err(unreadable)));
}

#[test]
fn encoded_to____request_it_belongs_to____can_be_read_later() {
    let yes = answer(Ok(vec![1]));

    let encoded = yes.encoded_to(RequestId::<bool>::new(7)).unwrap().unwrap();

    assert_eq!(encoded.decode(), Ok(true));
    assert!(yes.encoded_to(RequestId::<bool>::new(8)).is_none());
}
