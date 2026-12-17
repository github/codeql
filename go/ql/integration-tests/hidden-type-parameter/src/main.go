package main

import "example.com/dep"

func main() {
	_ = new(dep.T).M[int]()
}
