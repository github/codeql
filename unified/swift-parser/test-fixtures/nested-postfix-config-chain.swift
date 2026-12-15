let conditionalChain = base
    #if FIRST
        #if SECOND
            .first()
        #endif
        #if THIRD
            .second()
        #endif
    #endif

let memberChain = base
    #if FIRST
        #if SECOND
            .first()
        #endif
        .second()
    #endif
