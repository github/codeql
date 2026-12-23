package com.github.codeql.utils.versions

import com.github.codeql.FileLogger
import com.github.codeql.utils.CallableReference
import org.jetbrains.kotlin.ir.UNDEFINED_OFFSET
import org.jetbrains.kotlin.ir.declarations.IrParameterKind
import org.jetbrains.kotlin.ir.declarations.IrSimpleFunction
import org.jetbrains.kotlin.ir.expressions.IrBlockBody
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.expressions.IrReturn
import org.jetbrains.kotlin.ir.expressions.IrRichFunctionReference
import org.jetbrains.kotlin.ir.expressions.IrRichPropertyReference
import org.jetbrains.kotlin.ir.types.isUnit
import org.jetbrains.kotlin.ir.util.deepCopyWithSymbols

/** Returns whether this is a rich reference, even if normalisation failed and logged an error. */
fun IrExpression.withRichCallableReference(
    logger: FileLogger,
    extract: (CallableReference) -> Unit
): Boolean {
    val reference =
        when (this) {
            is IrRichFunctionReference ->
                CallableReference.fromRichFunction(
                    this,
                    boundValues,
                    reflectionTargetSymbol,
                    invokeFunction,
                    ::toClassicAdapter,
                    logger
                )
            is IrRichPropertyReference ->
                CallableReference.fromRichProperty(
                    this,
                    boundValues,
                    reflectionTargetSymbol,
                    getterFunction,
                    setterFunction != null,
                    logger
                )
            else -> return false
        }
    reference?.let(extract)
    return true
}

/**
 * Copies a rich reference's adapter into the shape of the classic adapter: a bound receiver is an
 * extension receiver rather than the first value parameter, and a Unit result is not returned.
 * The copy keeps the compiler's IR unchanged.
 */
private fun toClassicAdapter(invoke: IrSimpleFunction, hasBoundReceiver: Boolean): IrSimpleFunction =
    invoke.deepCopyWithSymbols(invoke.parent).also { adapter ->
        if (hasBoundReceiver) {
            adapter.parameters.first().kind = IrParameterKind.ExtensionReceiver
        }
        val body = adapter.body as? IrBlockBody ?: return@also
        val result = (body.statements.singleOrNull() as? IrReturn)?.value
        if (result != null && adapter.returnType.isUnit()) {
            body.statements[0] = result
        }
        // Classic adapters locate their body at the reference.
        (listOf(body) + body.statements).filter { it.startOffset == UNDEFINED_OFFSET }.forEach {
            it.startOffset = adapter.startOffset
            it.endOffset = adapter.endOffset
        }
    }
