package com.github.codeql.utils

import org.jetbrains.kotlin.ir.declarations.IrSimpleFunction
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.expressions.IrFunctionReference
import org.jetbrains.kotlin.ir.symbols.IrFunctionSymbol
import org.jetbrains.kotlin.ir.symbols.IrSymbol

sealed interface CallableReference {
    sealed interface Function : CallableReference {
        data class Classic(val expression: IrFunctionReference) : Function

        data class Rich(
            val boundValues: List<IrExpression>,
            val target: IrFunctionSymbol?,
            val invoke: IrSimpleFunction,
        ) : Function
    }

    data class Property(
        val boundValues: List<IrExpression>,
        val target: IrSymbol?,
        val getter: IrSimpleFunction,
        val setter: IrSimpleFunction?,
        val metadataOnly: Boolean,
    ) : CallableReference
}
