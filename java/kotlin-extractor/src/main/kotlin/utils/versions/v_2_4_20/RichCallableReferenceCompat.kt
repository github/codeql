package com.github.codeql.utils.versions

import com.github.codeql.utils.CallableReference
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.expressions.IrRichFunctionReference
import org.jetbrains.kotlin.ir.expressions.IrRichPropertyReference
import org.jetbrains.kotlin.ir.expressions.IrStatementOrigin

fun IrExpression.asRichCallableReference(): CallableReference? =
    when (this) {
        is IrRichFunctionReference ->
            CallableReference.Function.fromAdapter(boundValues, reflectionTargetSymbol, invokeFunction)
        is IrRichPropertyReference ->
            CallableReference.Property(
                boundValues,
                reflectionTargetSymbol,
                getterFunction,
                setterFunction,
                origin == IrStatementOrigin.PROPERTY_REFERENCE_FOR_DELEGATE && getterFunction.body == null
            )
        else -> null
    }
