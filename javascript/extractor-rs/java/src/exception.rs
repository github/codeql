//! The `toString` of the `java.lang.Error`s that the extractor reproduces where Java runs out of
//! stack or heap.

/// `StackOverflowError#toString` (the JVM throws it without a message).
pub const STACK_OVERFLOW: &str = "java.lang.StackOverflowError";

/// `OutOfMemoryError#toString` for an exhausted heap.
pub const OUT_OF_MEMORY: &str = "java.lang.OutOfMemoryError: Java heap space";
