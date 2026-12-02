//! The settings files are extracted with. Port of `com.semmle.js.extractor.ExtractorConfig`.

use codeql_js_parser::jcorn::{self, SourceType};

use crate::extract::ast::Platform;
use crate::markup::html::HtmlHandling;
use crate::text::Charset;

/// The settings files are extracted with: `AutoBuild` has one for the source files and one for
/// the bundled externs, `Main` one from its flags. Java's `fileType` and `virtualSourceRoot` are
/// kept by the driver.
///
/// Port of `com.semmle.js.extractor.ExtractorConfig`.
#[derive(Clone, Debug)]
pub struct ExtractorConfig {
    /// The settings the parser reads, including the ECMAScript version and whether parse errors
    /// are tolerated, which the extractor reads as well.
    pub parser: jcorn::Config,
    /// The configured source type; `Auto` lets the extractor decide per file.
    pub source_type: SourceType,
    pub platform: Platform,
    pub externs: bool,
    pub allow_minified: bool,
    /// Whether to emit `lines` tuples.
    pub extract_lines: bool,
    pub html_handling: HtmlHandling,
    pub default_encoding: Charset,
}

impl ExtractorConfig {
    /// The defaults of `new ExtractorConfig(experimental)`; `AutoBuild` uses `experimental`, the
    /// legacy `Main` entry point does not unless given `--experimental`.
    pub fn new(experimental: bool) -> Self {
        ExtractorConfig {
            parser: jcorn::Config::new(experimental),
            source_type: SourceType::Auto,
            platform: Platform::Auto,
            externs: false,
            allow_minified: false,
            extract_lines: false,
            html_handling: HtmlHandling::Elements,
            default_encoding: Charset::UTF_8,
        }
    }

    /// The configuration as part of TRAP cache keys: every setting, written out in the style of
    /// Java's `ExtractorConfig#toString` (which Java hashes).
    ///
    /// Every setting can change the TRAP of a file, so a new setting must be added here. Changing
    /// the text only makes cache lookups miss, but a change to the TRAP of a configuration must
    /// bump [`crate::driver::trapcache::CACHE_VERSION`].
    pub fn cache_key(&self) -> String {
        let ExtractorConfig {
            parser:
                jcorn::Config {
                    ecma_version,
                    esnext,
                    moz_extensions,
                    jscript,
                    jsx,
                    v8_extensions,
                    e4x,
                    tolerate_parse_errors,
                },
            source_type,
            platform,
            externs,
            allow_minified,
            extract_lines,
            html_handling,
            default_encoding,
        } = self;
        let platform = match platform {
            Platform::Web => "web",
            Platform::Node => "node",
            Platform::Auto => "auto",
        };
        let html_handling = match html_handling {
            HtmlHandling::None => "NONE",
            HtmlHandling::Elements => "ELEMENTS",
            HtmlHandling::All => "ALL",
        };
        format!(
            "ExtractorConfig [ecmaVersion={}, externs={externs}, platform={platform}, \
             mozExtensions={moz_extensions}, jscript={jscript}, jsx={jsx}, esnext={esnext}, \
             v8Extensions={v8_extensions}, e4x={e4x}, \
             tolerateParseErrors={tolerate_parse_errors}, allowMinified={allow_minified}, \
             htmlHandling={html_handling}, sourceType={}, extractLines={extract_lines}, \
             defaultEncoding={}]",
            ecma_version.version(),
            source_type.as_str(),
            default_encoding.name(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_lists_every_setting() {
        assert_eq!(
            ExtractorConfig::new(true).cache_key(),
            "ExtractorConfig [ecmaVersion=2024, externs=false, platform=auto, \
             mozExtensions=true, jscript=true, jsx=true, esnext=true, v8Extensions=true, \
             e4x=true, tolerateParseErrors=true, allowMinified=false, htmlHandling=ELEMENTS, \
             sourceType=auto, extractLines=false, defaultEncoding=UTF-8]"
        );
        let config = ExtractorConfig {
            source_type: SourceType::CommonjsModule,
            platform: Platform::Node,
            externs: true,
            html_handling: HtmlHandling::All,
            default_encoding: Charset::for_name("ISO-8859-1").unwrap(),
            ..ExtractorConfig::new(false)
        };
        assert_eq!(
            config.cache_key(),
            "ExtractorConfig [ecmaVersion=2019, externs=true, platform=node, \
             mozExtensions=false, jscript=false, jsx=true, esnext=false, v8Extensions=false, \
             e4x=false, tolerateParseErrors=true, allowMinified=false, htmlHandling=ALL, \
             sourceType=commonjs_module, extractLines=false, defaultEncoding=ISO-8859-1]"
        );
    }
}
