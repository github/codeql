// semmle-extractor-options: -std=c++17

typedef decltype(sizeof(0)) size_t;

namespace std {
	template<class T> struct tuple_size;
	template<size_t I, class T> struct tuple_element;
}

struct Pair {
	int first;
	int second;
};

Pair getPair();

int test_structured_binding_aggregate()
{
	auto [a, b] = getPair(); // $ SPURIOUS: Alert // GOOD: b is not used, but a is
	return a;
}

struct TupleLike {
	int first;
	int second;

	template<size_t I>
	int get() const { return I == 0 ? first : second; }
};

template<> struct std::tuple_size<TupleLike> { static const size_t value = 2; };
template<> struct std::tuple_element<0, TupleLike> { using type = int; };
template<> struct std::tuple_element<1, TupleLike> { using type = int; };

TupleLike getTupleLike();

int test_structured_binding_tuple_like()
{
	auto [a, b] = getTupleLike(); // $ SPURIOUS: Alert // GOOD: b is not used, but a is
	return a;
}

void test_structured_binding_unused()
{
	auto [a, b] = getPair(); // $ Alert // BAD: neither a nor b is used
}
