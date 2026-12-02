package com.github.codeql.utils.versions

import org.jetbrains.kotlin.ir.declarations.IrExternalPackageFragment
import org.jetbrains.kotlin.ir.declarations.impl.IrExternalPackageFragmentImpl
import org.jetbrains.kotlin.ir.symbols.IrExternalPackageFragmentSymbol
import org.jetbrains.kotlin.name.FqName

fun createExternalPackageFragment(
    symbol: IrExternalPackageFragmentSymbol,
    fqName: FqName
): IrExternalPackageFragment = IrExternalPackageFragmentImpl(symbol, fqName)
