namespace std {
enum class byte : unsigned char {};
}

int test1(int i) {
  int intArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  int *intPointer = intArray;
  // BAD: the offset is already automatically scaled by sizeof(int),
  // so this code will compute the wrong offset.
  return *(intPointer + (i * sizeof(int))); // $ Alert
}

int test2(int i) {
  int intArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  int *intPointer = intArray;
  // BAD: the offset is already automatically scaled by sizeof(int),
  // so this code will compute the wrong offset.
  return *(intPointer - (i * sizeof(int))); // $ Alert
}

int test3(int i) {
  int intArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  int *intPointer = intArray;
  // BAD: the offset is already automatically scaled by sizeof(int),
  // so this code will compute the wrong offset.
  return *(intPointer + sizeof(int)); // $ Alert
}

int test4(int i) {
  int intArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  int *intPointer = intArray;
  // BAD: the offset is already automatically scaled by sizeof(int),
  // so this code will compute the wrong offset.
  return *(intPointer - sizeof(int)); // $ Alert
}

int test5(int i, int j) {
  int intArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  int *intPointer = intArray;
  // BAD: the offset is already automatically scaled by sizeof(int),
  // so this code will compute the wrong offset.
  return *(intPointer + (i * sizeof(int) * j)); // $ Alert
}

void test6(int i) {
  char charArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  char *charPointer = charArray;
  void *voidPointer = charArray;
  std::byte *bytePointer = (std::byte *)(charArray);
  char v;

  v = *(charPointer + i); // GOOD
  v = *(charPointer + (i * sizeof(char))); // GOOD
  v = *(char *)(voidPointer + i); // GOOD
  v = *(char *)(voidPointer + (i * sizeof(char))); // GOOD
  v = *(char *)(bytePointer + i); // GOOD
  v = *(char *)(bytePointer + (i * sizeof(char))); // GOOD
}

void test7(int i) {
  int intArray[10] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10 };
  int *intPointer = intArray;
  char *charPointer = (char *)intArray;
  void *voidPointer = intArray;
  std::byte *bytePointer = (std::byte *)(intArray);
  int v;

  v = *(intPointer + i); // GOOD
  v = *(intPointer + (i * sizeof(int))); // $ Alert // BAD: scaled twice by sizeof(int)
  v = *(charPointer + i); // GOOD (actually rather dubious, but this could be correct code)
  v = *(charPointer + (i * sizeof(int))); // GOOD
  v = *(int *)(voidPointer + i); // GOOD (actually rather dubious, but this could be correct code)
  v = *(int *)(voidPointer + (i * sizeof(int))); // GOOD
  v = *(int *)(bytePointer + i); // GOOD (actually rather dubious, but this could be correct code)
  v = *(int *)(bytePointer + (i * sizeof(int))); // GOOD
}

typedef unsigned long size_t;

void *malloc(size_t size);

class MyABC
{
public:
  int a, b, c;
};

typedef unsigned char myChar;
typedef unsigned int myInt;

class MyTest8Class
{
public:
  MyTest8Class() :
    myCharsPointer((myChar *)malloc(sizeof(MyABC) * 2)),
    myIntsPointer((myInt *)malloc(sizeof(MyABC) * 2))
  {
    myChar *secondPtr = myCharsPointer + sizeof(MyABC); // GOOD
    myInt *secondPtrInt = myIntsPointer + sizeof(MyABC); // $ Alert // BAD
  }

private:
  myChar * const myCharsPointer;
  myInt * const myIntsPointer;
};

typedef unsigned char uint8_t;
typedef unsigned short uint16_t;
typedef unsigned int uint32_t;

void test_buildless(const char *p_c, const short *p_short, const int *p_int, const uint8_t *p_8, const uint16_t *p_16, const uint32_t *p_32);
