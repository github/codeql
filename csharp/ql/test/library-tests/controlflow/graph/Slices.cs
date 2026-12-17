class Slices
{
    static bool Bare(int[] value) => value is [1, .., 2];

    static bool Capture(int[] value) => value is [1, .. var tail, 2];

    static bool Discard(int[] value) => value is [1, .. _, 2];

    static bool Property(int[] value) => value is [1, .. { Length: 2 }, 2];

    static bool List(int[] value) => value is [1, .. [3], 2];

    static bool NegatedList(int[] value) => value is [1, .. not [3], 2];
}
