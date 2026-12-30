
struct MyStruct
{
	int x, y, z, w;
};

void test_large(MyStruct *ptr)
{
	MyStruct *new_ptr = ptr + 1; // GOOD
}
