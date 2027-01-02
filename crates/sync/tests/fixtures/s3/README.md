# Answers of S3 services

One HTTP answer a file: the status line, the headers, an empty line, the body. Lines above the status line that start with `#` say where it comes from.

- `minio/`: recorded from a MinIO server on 127.0.0.1, with a throwaway key and bucket.
- `aws/` and `r2/`: **written from the documentation of Amazon and Cloudflare, and not recorded.** The codes, statuses and messages are those of the pages named in each file. Headers the documentation does not give are left out.
