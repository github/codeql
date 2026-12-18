package com.github.codeql.utils.versions

import org.jetbrains.kotlin.ir.declarations.IrFunction
import org.jetbrains.kotlin.ir.declarations.IrParameterKind
import org.jetbrains.kotlin.ir.declarations.IrValueParameter

fun parameterIndexExcludingReceivers(vp: IrValueParameter): Int {
    val function = vp.parent as? IrFunction ?: return vp.indexInParameters
    return when (vp.kind) {
        IrParameterKind.DispatchReceiver -> if (function.codeQlExtensionReceiverParameter == null) -1 else -2
        IrParameterKind.ExtensionReceiver -> -1
        else -> function.codeQlValueParameters.indexOf(vp)
    }
}
