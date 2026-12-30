package dep

type T struct{}

func (*T) M[U any]() *U {
	return nil
}
