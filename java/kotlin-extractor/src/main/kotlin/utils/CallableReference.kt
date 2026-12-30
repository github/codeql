package com.github.codeql.utils

import com.github.codeql.FileLogger
import com.github.codeql.utils.versions.codeQlExtensionReceiver
import com.github.codeql.utils.versions.codeQlExtensionReceiverParameter
import com.github.codeql.utils.versions.codeQlGetTypeArgument
import com.github.codeql.utils.versions.codeQlTypeArgumentsCount
import org.jetbrains.kotlin.ir.declarations.IrDeclarationOrigin
import org.jetbrains.kotlin.ir.declarations.IrLocalDelegatedProperty
import org.jetbrains.kotlin.ir.declarations.IrProperty
import org.jetbrains.kotlin.ir.declarations.IrSimpleFunction
import org.jetbrains.kotlin.ir.expressions.IrBlockBody
import org.jetbrains.kotlin.ir.expressions.IrExpression
import org.jetbrains.kotlin.ir.expressions.IrFunctionReference
import org.jetbrains.kotlin.ir.expressions.IrLocalDelegatedPropertyReference
import org.jetbrains.kotlin.ir.expressions.IrMemberAccessExpression
import org.jetbrains.kotlin.ir.expressions.IrPropertyReference
import org.jetbrains.kotlin.ir.expressions.IrReturn
import org.jetbrains.kotlin.ir.expressions.IrStatementOrigin
import org.jetbrains.kotlin.ir.expressions.IrTypeOperator
import org.jetbrains.kotlin.ir.expressions.IrTypeOperatorCall
import org.jetbrains.kotlin.ir.symbols.IrFieldSymbol
import org.jetbrains.kotlin.ir.symbols.IrFunctionSymbol
import org.jetbrains.kotlin.ir.symbols.IrSimpleFunctionSymbol
import org.jetbrains.kotlin.ir.symbols.IrSymbol
import org.jetbrains.kotlin.ir.types.IrType

/**
 * A callable reference in the shape of classic (pre-2.4) Kotlin IR, which is what the extractor
 * emits. Rich references produced by newer compilers are normalised into this shape so that every
 * compiler version yields the same database.
 */
sealed interface CallableReference {
    val dispatchReceiver: IrExpression?
    val extensionReceiver: IrExpression?
    val typeArguments: List<IrType>

    /**
     * A reference to [target]. For an adapted reference, [adapter] is the local function Kotlin
     * generated to adapt the source callable, and [target] refers to it.
     */
    data class Function(
        val target: IrFunctionSymbol,
        override val dispatchReceiver: IrExpression?,
        override val extensionReceiver: IrExpression?,
        override val typeArguments: List<IrType>,
        val adapter: IrSimpleFunction? = null,
    ) : CallableReference

    data class Property(
        val getter: IrSimpleFunctionSymbol?,
        val setter: IrSimpleFunctionSymbol?,
        val field: IrFieldSymbol?,
        override val dispatchReceiver: IrExpression?,
        override val extensionReceiver: IrExpression?,
        override val typeArguments: List<IrType>,
    ) : CallableReference

    companion object {
        fun fromClassic(expression: IrFunctionReference, logger: FileLogger): Function {
            val target =
                if (expression.origin == IrStatementOrigin.ADAPTED_FUNCTION_REFERENCE)
                // For an adaptation (e.g. to adjust the number or type of arguments or results),
                // the symbol field points at the adapter while `.reflectionTarget` points at the
                // source-level target.
                expression.symbol
                else
                // TODO: Consider whether we could always target the symbol
                expression.reflectionTarget
                        ?: run {
                            logger.warnElement(
                                "Expected to find reflection target for function reference. Using underlying symbol instead.",
                                expression
                            )
                            expression.symbol
                        }
            return Function(
                target,
                expression.dispatchReceiver,
                expression.codeQlExtensionReceiver,
                expression.typeArgumentList()
            )
        }

        fun fromClassic(expression: IrPropertyReference) =
            Property(
                expression.getter,
                expression.setter,
                expression.field,
                expression.dispatchReceiver,
                expression.codeQlExtensionReceiver,
                expression.typeArgumentList()
            )

        fun fromClassic(expression: IrLocalDelegatedPropertyReference) =
            Property(
                expression.getter,
                expression.setter,
                null,
                expression.dispatchReceiver,
                expression.codeQlExtensionReceiver,
                expression.typeArgumentList()
            )

        /**
         * Kotlin generates [invoke] as a local function. For a plain reference it only forwards
         * to [reflectionTarget]; otherwise it is the adapter that classic IR declares alongside
         * the reference. [toClassicAdapter] converts it into the classic adapter shape.
         */
        fun fromRichFunction(
            expression: IrExpression,
            boundValues: List<IrExpression>,
            reflectionTarget: IrFunctionSymbol?,
            invoke: IrSimpleFunction,
            toClassicAdapter: (IrSimpleFunction, Boolean) -> IrSimpleFunction,
            logger: FileLogger,
        ): Function? {
            if (boundValues.size > 1) {
                // Without context parameters, a reference binds at most one receiver.
                logger.errorElement("Unexpected: callable reference with several bound values", expression)
                return null
            }
            val bound = boundValues.singleOrNull()
            if (invoke.origin != IrDeclarationOrigin.LOCAL_FUNCTION_FOR_LAMBDA) {
                val adapter = toClassicAdapter(invoke, bound != null)
                return Function(adapter.symbol, null, bound, emptyList(), adapter)
            }
            if (reflectionTarget == null) {
                logger.errorElement("Expected to find reflection target for function reference", expression)
                return null
            }
            val isDispatch = reflectionTarget.owner.dispatchReceiverParameter != null
            return Function(
                reflectionTarget,
                bound.takeIf { isDispatch },
                bound.takeUnless { isDispatch },
                forwardedTypeArguments(invoke)
            )
        }

        fun fromRichProperty(
            expression: IrExpression,
            boundValues: List<IrExpression>,
            reflectionTarget: IrSymbol?,
            getterAdapter: IrSimpleFunction,
            isMutable: Boolean,
            logger: FileLogger,
        ): Property? {
            if (boundValues.size > 1) {
                // Without context parameters, a reference binds at most one receiver.
                logger.errorElement("Unexpected: callable reference with several bound values", expression)
                return null
            }
            val bound = boundValues.singleOrNull()
            val (getter, setter, field) =
                when (val target = reflectionTarget?.owner) {
                    // Like classic IR, only reference the field of a property without a getter
                    // (a Java field).
                    is IrProperty ->
                        Triple(
                            target.getter?.symbol,
                            // Like classic IR, omit a setter the reference cannot use.
                            target.setter?.symbol.takeIf { isMutable },
                            target.backingField?.symbol.takeIf { target.getter == null }
                        )
                    is IrLocalDelegatedProperty ->
                        Triple(target.getter.symbol, target.setter?.symbol.takeIf { isMutable }, null)
                    else -> {
                        logger.errorElement("Unexpected property reference target", expression)
                        return null
                    }
                }
            val isExtension = (getter ?: setter)?.owner?.codeQlExtensionReceiverParameter != null
            return Property(
                getter,
                setter,
                field,
                bound.takeUnless { isExtension },
                bound.takeIf { isExtension },
                forwardedTypeArguments(getterAdapter)
            )
        }

        private fun IrMemberAccessExpression<*>.typeArgumentList() =
            (0 until codeQlTypeArgumentsCount).mapNotNull { codeQlGetTypeArgument(it) }

        // The type arguments of the call that a generated accessor forwards to, which classic IR
        // stores on the reference itself.
        private fun forwardedTypeArguments(function: IrSimpleFunction): List<IrType> {
            val statement = (function.body as? IrBlockBody)?.statements?.singleOrNull()
            val value = (statement as? IrReturn)?.value ?: statement
            val call =
                (value as? IrTypeOperatorCall)
                    ?.takeIf { it.operator == IrTypeOperator.IMPLICIT_COERCION_TO_UNIT }
                    ?.argument ?: value
            return (call as? IrMemberAccessExpression<*>)?.typeArgumentList().orEmpty()
        }
    }
}
