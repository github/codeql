---
category: minorAnalysis
---
* A constant `"/"` that starts a string, as in `"/" + input`, is no longer treated as a prefix that restricts the host of a URL, since the result can be a network-path reference such as `//evil.com/`. A `"/"` that follows another part of the string, as in `host + "/" + input`, is still treated as restricting the host. This may result in additional alerts in `java/ssrf`, `java/unvalidated-url-redirection` and `java/android/unsafe-android-webview-fetch`.
