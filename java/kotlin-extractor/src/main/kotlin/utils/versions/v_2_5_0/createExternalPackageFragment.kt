package com.github.codeql.utils.versions

import org.jetbrains.kotlin.ir.declarations.IrExternalPackageFragment
import org.jetbrains.kotlin.ir.declarations.impl.IrExternalPackageFragmentImpl
import org.jetbrains.kotlin.ir.symbols.IrExternalPackageFragmentSymbol
import org.jetbrains.kotlin.ir.util.IrErrorModuleFragment
import org.jetbrains.kotlin.name.FqName

// The fragment now needs a module. As in the compiler's own
// `JvmIrSpecialAnnotationSymbolProvider`, a placeholder module is sufficient for the synthetic
// packages we create.
fun createExternalPackageFragment(
    symbol: IrExternalPackageFragmentSymbol,
    fqName: FqName
): IrExternalPackageFragment =
    IrExternalPackageFragmentImpl(symbol, fqName, IrErrorModuleFragment)
