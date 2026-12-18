package com.github.codeql.utils

import com.github.codeql.FileLogger
import com.github.codeql.utils.versions.codeQlExtensionReceiver
import com.github.codeql.utils.versions.codeQlExtensionReceiverParameter
import com.github.codeql.utils.versions.codeQlGetTypeArgument
import com.github.codeql.utils.versions.codeQlTypeArgumentsCount
import com.github.codeql.utils.versions.codeQlValueParameters
import org.jetbrains.kotlin.ir.declarations.IrSimpleFunction
import org.jetbrains.kotlin.ir.expressions.IrBlockBody
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.expressions.IrFunctionAccessExpression
import org.jetbrains.kotlin.ir.expressions.IrFunctionReference
import org.jetbrains.kotlin.ir.expressions.IrReturn
import org.jetbrains.kotlin.ir.expressions.IrStatementOrigin
import org.jetbrains.kotlin.ir.symbols.IrConstructorSymbol
import org.jetbrains.kotlin.ir.symbols.IrFunctionSymbol
import org.jetbrains.kotlin.ir.symbols.IrSymbol
import org.jetbrains.kotlin.ir.types.IrSimpleType
import org.jetbrains.kotlin.ir.types.IrType
import org.jetbrains.kotlin.ir.types.IrTypeArgument

sealed interface CallableReference {
    data class Function(
        val captures: List<Capture>,
        val argumentTypes: List<IrType>,
        val returnType: IrType,
        val invocation: Invocation,
    ) : CallableReference {
        data class Capture(val value: IrExpression, val name: String, val receiver: Receiver? = null)

        enum class Receiver { DISPATCH, EXTENSION }

        sealed interface Invocation {
            data class Synthesised(
                val target: IrFunctionSymbol,
                val expressionTypeArguments: List<IrType>,
                val classTypeArguments: List<IrTypeArgument>?,
            ) : Invocation

            data class Adapter(
                val function: IrSimpleFunction,
                val target: IrFunctionSymbol?,
                val classTypeArguments: List<IrTypeArgument>?,
            ) : Invocation
        }

        companion object {
            fun fromClassic(
                expression: IrFunctionReference,
                typeArguments: List<IrTypeArgument>,
                logger: FileLogger,
            ): Function? {
                // Adapted references call the adapter, not the source callable.
                val target =
                    if (expression.origin == IrStatementOrigin.ADAPTED_FUNCTION_REFERENCE) expression.symbol
                    else expression.reflectionTarget ?: run {
                        logger.warnElement(
                            "Expected to find reflection target for function reference. Using underlying symbol instead.",
                            expression
                        )
                        expression.symbol
                    }
                val dispatch = expression.dispatchReceiver
                val extension = expression.codeQlExtensionReceiver
                if (dispatch != null && extension != null) {
                    logger.errorElement("Unexpected: dispatchReceiver and extensionReceiver are both non-null", expression)
                    return null
                }
                if (target.owner.dispatchReceiverParameter != null && target.owner.codeQlExtensionReceiverParameter != null) {
                    logger.errorElement("Unexpected: dispatch and extension parameters are both non-null", expression)
                    return null
                }
                val parameterTypes = typeArguments.map {
                    it as? IrType ?: run {
                        logger.errorElement(
                            "Unexpected: Non-IrType (${it.javaClass}) function reference parameter.",
                            expression
                        )
                        return null
                    }
                }
                val returnType = parameterTypes.last()
                val captures = when {
                    dispatch != null -> listOf(Capture(dispatch, "<dispatchReceiver>", Receiver.DISPATCH))
                    extension != null -> listOf(Capture(extension, "<extensionReceiver>", Receiver.EXTENSION))
                    else -> emptyList()
                }
                val invocation = if (target is IrConstructorSymbol) {
                    Invocation.Synthesised(target, listOf(returnType), (returnType as? IrSimpleType)?.arguments)
                } else {
                    val receiverType = (dispatch?.type as? IrSimpleType)
                        ?: (parameterTypes.firstOrNull() as? IrSimpleType)
                            .takeIf { target.owner.dispatchReceiverParameter != null }
                    Invocation.Synthesised(
                        target,
                        (0 until expression.codeQlTypeArgumentsCount).mapNotNull { expression.codeQlGetTypeArgument(it) },
                        receiverType?.arguments
                    )
                }
                return Function(captures, parameterTypes.dropLast(1), returnType, invocation)
            }

            fun fromAdapter(
                boundValues: List<IrExpression>,
                target: IrFunctionSymbol?,
                adapter: IrSimpleFunction,
            ): Function =
                Function(
                    boundValues.mapIndexed { i, value -> Capture(value, "<capture$i>") },
                    adapter.codeQlValueParameters.drop(boundValues.size).map { it.type },
                    adapter.returnType,
                    Invocation.Adapter(adapter, target, target?.let { adapterTargetTypeArguments(it, adapter) })
                )
        }
    }

    data class Property(
        val boundValues: List<IrExpression>,
        val target: IrSymbol?,
        val getter: IrSimpleFunction,
        val setter: IrSimpleFunction?,
        val metadataOnly: Boolean,
    ) : CallableReference

    companion object {
        fun adapterTargetTypeArguments(
            target: IrFunctionSymbol,
            adapter: IrSimpleFunction,
        ): List<IrTypeArgument>? {
            val statement = (adapter.body as? IrBlockBody)?.statements?.singleOrNull() as? IrReturn
            val call = statement?.value as? IrFunctionAccessExpression
            if (call?.symbol != target) return null
            val receiverType = if (target is IrConstructorSymbol) call.type else call.dispatchReceiver?.type
            return (receiverType as? IrSimpleType)?.arguments
        }
    }
}
