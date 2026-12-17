let x1 = "hello"
let x2 = "hello \(123) world"
let x3 = "hello \(arg: 123) world"
let x4 = "hello \(1, 2, 3) world"
let x5 = "tab\t \"quoted\" \\ \u{41}\u{1F600} \0"
let x6 = #"raw \n "quoted" \#t"#
let x7 = """
    first
      second \
    third
    """
let x8 = ##"""
  raw \(x) \##(x) \#n \##n
  """##
