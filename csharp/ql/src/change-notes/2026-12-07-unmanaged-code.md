---
category: minorAnalysis
---
* The `cs/unmanaged-code`, `cs/call-to-unmanaged-code` and `cs/externs-per-type` queries now only consider `extern` methods that are implemented by unmanaged code, that is, methods with a `DllImport` or `MethodImpl(MethodImplOptions.InternalCall)` attribute, or methods declared in a `ComImport` type. Methods with a `LibraryImport` attribute are now also considered unmanaged. This removes false positives for, for example, `extern` methods with an `UnsafeAccessor` attribute.
