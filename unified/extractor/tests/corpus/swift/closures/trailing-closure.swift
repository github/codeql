xs.map { $0 * 2 }
xs.map({ $0 * 2 })
foo(value: 1) { 2 } completion: { 3 }
#foo(value: 1) { 2 } completion: { 3 }
xs[0] { 2 } completion: { 3 }
[Box<Int>](value: 1) { 2 } completion: { 3 }
