//! Buckets: S3 over whatever speaks HTTP, and the patience to try again. The trait is in `doors`.

pub mod http;
pub mod retry;
pub mod s3;
