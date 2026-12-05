func f(_ x: Int) {
    switch x {
    #if DEBUG
        case 0: break
        case 1: break
    #elseif RELEASE
        case 2: break
    #else
        case 3: break
    #endif
    default: break
    }
}
