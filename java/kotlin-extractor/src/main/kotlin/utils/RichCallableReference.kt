package com.github.codeql.utils

import org.jetbrains.kotlin.ir.declarations.IrSimpleFunction
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.symbols.IrFunctionSymbol
import org.jetbrains.kotlin.ir.symbols.IrSymbol

sealed interface RichCallableReference {
    val boundValues: List<IrExpression>

    data class Function(
        override val boundValues: List<IrExpression>,
        val target: IrFunctionSymbol?,
        val invoke: IrSimpleFunction,
    ) : RichCallableReference

    data class Property(
        override val boundValues: List<IrExpression>,
        val target: IrSymbol?,
        val getter: IrSimpleFunction,
        val setter: IrSimpleFunction?,
        val metadataOnly: Boolean,
    ) : RichCallableReference
}
