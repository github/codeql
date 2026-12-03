import codeql.rust.elements.internal.ExtractorStep

from ExtractorStep step
where step.getAction() = ["LoadSource", "Parse", "Extract"]
select step
