---
category: minorAnalysis
---
* A standalone `"/"` prefix no longer sanitizes subsequent untrusted values in hostname sanitization unless it is preceded by content that may supply a hostname or path segment (for example, `"/" + input` is no longer sanitized, while `host + "/" + input` remains sanitized). This may result in additional alerts in `java/ssrf`, `java/unvalidated-url-redirection`, and `java/android/unsafe-android-webview-fetch`.
