package com.github.codeql.utils.versions

import com.github.codeql.utils.RichCallableReference
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.expressions.IrRichFunctionReference
import org.jetbrains.kotlin.ir.expressions.IrRichPropertyReference
import org.jetbrains.kotlin.ir.expressions.IrStatementOrigin

fun IrExpression.asRichCallableReference(): RichCallableReference? =
    when (this) {
        is IrRichFunctionReference ->
            RichCallableReference.Function(boundValues, reflectionTargetSymbol, invokeFunction)
        is IrRichPropertyReference ->
            RichCallableReference.Property(
                boundValues,
                reflectionTargetSymbol,
                getterFunction,
                setterFunction,
                origin == IrStatementOrigin.PROPERTY_REFERENCE_FOR_DELEGATE && getterFunction.body == null
            )
        else -> null
    }
