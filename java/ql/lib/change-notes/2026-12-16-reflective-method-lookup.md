---
category: minorAnalysis
---
* `ReflectiveGetMethodCall.inferAccessedMethod()` now excludes overloads whose parameter count or types do not match the known argument count or class literals passed to `getMethod` or `getDeclaredMethod`. It also considers erased signatures exposed by compiler-generated bridge methods.
