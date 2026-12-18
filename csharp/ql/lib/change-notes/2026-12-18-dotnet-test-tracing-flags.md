---
category: fix
---
* Fixed an issue where the C# extractor's build tracing inserted `-p:UseSharedCompilation=false -p:EmitCompilerGeneratedFiles=true` just before the last option of a `dotnet test` command instead of appending them. This could change the meaning of the command when the last option was the value of a preceding option.
