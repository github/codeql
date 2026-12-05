@echo off
setlocal DisableDelayedExpansion

rem The extractor reads CODEQL_THREADS itself; it does not bound its memory by CODEQL_RAM.
set "LGTM_SRC=%CD%"

type NUL && "%CODEQL_EXTRACTOR_JAVASCRIPT_ROOT%\tools\%CODEQL_PLATFORM%\extractor.exe" autobuild

exit /b %ERRORLEVEL%
