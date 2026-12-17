// Escape sequences
"tab\there \"quoted\" \\ \u{1F600} \0 \'"

// Raw string
#"raw \n "quoted" \#n \#(x)"#

// Multi-line string
let s = """
    first line
      indented "quote"
    continued \
    line \(x) end
    escaped \"""
    """

// Raw multi-line string
##"""
  raw \(x) \##(y)
  done
  """##

// Multi-line string without interpolation
"""
  one
    two \t
  three \
  four
  """

// Raw string without interpolation
#"no \(interpolation) here \#t"#

// Empty strings
""
"""
"""
