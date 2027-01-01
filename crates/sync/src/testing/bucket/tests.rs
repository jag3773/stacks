use futures::executor::block_on;

use super::*;

fn create(bucket: &MemoryBucket, key: &str) -> Result<Created, BucketError> {
    block_on(bucket.create(key, key.as_bytes().to_vec()))
}

#[test]
fn an_object_is_written_once_and_read_whole_or_in_part() {
    let bucket = MemoryBucket::new();
    assert_eq!(create(&bucket, "a/1"), Ok(Created::New));
    assert_eq!(block_on(bucket.create("a/1", b"other".to_vec())), Ok(Created::Taken));
    let read = |key, part, max| block_on(bucket.read(key, part, max));
    assert_eq!(read("a/1", None, 3), Ok(Some(b"a/1".to_vec())));
    assert_eq!(read("a/1", None, 2), Err(BucketError::TooLarge));
    assert_eq!(read("a/1", Some((1, 1)), 1), Ok(Some(b"/".to_vec())));
    assert_eq!(read("a/1", Some((1, 9)), 9), Ok(Some(b"/1".to_vec())));
    assert_eq!(read("a/1", Some((9, u64::MAX)), u64::MAX), Ok(Some(Vec::new())));
    assert_eq!(read("a/2", Some((0, 1)), 1), Ok(None));
    block_on(bucket.delete("a/1")).unwrap();
    assert_eq!((block_on(bucket.delete("a/1")), read("a/1", None, 9)), (Ok(()), Ok(None)));
}

#[test]
fn a_list_is_in_order_of_bytes_and_ends_where_the_prefix_does() {
    let bucket = MemoryBucket::new();
    for key in ["a/2", "a/10", "b/1", "a", "a0", "a/é"] {
        create(&bucket, key).unwrap();
    }
    let list = |prefix, max| block_on(bucket.list(prefix, max)).unwrap();
    assert_eq!(list("a/", 9), ["a/10", "a/2", "a/é"]);
    assert_eq!(list("a/", 1), ["a/10"]);
    assert!(list("a/", 0).is_empty() && list("c", 9).is_empty());
}

#[test]
fn a_fault_comes_at_its_call_and_once() {
    let bucket = MemoryBucket::new();
    bucket.fault(1, Fault::Before(BucketError::Timeout));
    bucket.fault(2, Fault::After(BucketError::Timeout));
    assert_eq!((create(&bucket, "a"), bucket.keys().len()), (Err(BucketError::Timeout), 0));
    assert_eq!((create(&bucket, "a"), bucket.keys().len()), (Err(BucketError::Timeout), 1));
    assert_eq!(create(&bucket, "a"), Ok(Created::Taken));
    assert_eq!(bucket.told(), ["create a"; 3]);
}

#[test]
fn a_killed_device_does_nothing_more_and_the_others_go_on() {
    for (fault, written) in [(Fault::Stop, 1), (Fault::StopAfter, 2)] {
        let bucket = MemoryBucket::new();
        let other = bucket.another();
        bucket.fault(2, fault);
        create(&bucket, "a").unwrap();
        for key in ["b", "c"] {
            let error = create(&bucket, key).unwrap_err();
            assert!(!error.passes(), "a kill is not tried again");
        }
        assert!(block_on(bucket.read("a", None, 9)).is_err() && block_on(bucket.list("", 9)).is_err());
        assert_eq!(other.keys().len(), written);
        assert_eq!(create(&other, "d"), Ok(Created::New));
        bucket.power().restore();
        assert_eq!(create(&bucket, "d"), Ok(Created::Taken));
    }
}

#[test]
fn nothing_is_done_before_it_is_waited_on() {
    let bucket = MemoryBucket::new();
    drop(bucket.create("a", Vec::new()));
    assert_eq!((bucket.calls(), bucket.keys().len()), (0, 0));
}

/// Two devices and more, each on its own thread, claim the numbers of one log.
#[test]
fn of_many_at_once_one_wins_each_name() {
    let bucket = MemoryBucket::new();
    let won: Vec<usize> = std::thread::scope(|s| {
        let claim = |way: MemoryBucket| {
            move || (0..200).filter(|n| create(&way, &format!("{n:04}")) == Ok(Created::New)).count()
        };
        let threads: Vec<_> = (0..4).map(|_| s.spawn(claim(bucket.another()))).collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!((won.iter().sum::<usize>(), bucket.keys().len()), (200, 200));
}
