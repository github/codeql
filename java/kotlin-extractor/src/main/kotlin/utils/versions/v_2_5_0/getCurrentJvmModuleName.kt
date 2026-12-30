package com.github.codeql.utils.versions

import org.jetbrains.kotlin.backend.common.extensions.IrPluginContext
import org.jetbrains.kotlin.ir.ObsoleteDescriptorBasedAPI
import org.jetbrains.kotlin.ir.declarations.IrModuleFragment

// `JvmCodegenUtil` and `IrPluginContext.moduleDescriptor` no longer exist, so this mirrors what
// `JvmCodegenUtil.getModuleName(pluginContext.moduleDescriptor)` used to do.
@OptIn(ObsoleteDescriptorBasedAPI::class)
@Suppress("UNUSED_PARAMETER")
fun getCurrentJvmModuleName(
    pluginContext: IrPluginContext,
    moduleFragment: IrModuleFragment
): String {
    val module = moduleFragment.descriptor
    return (module.stableName ?: module.name).asString().removeSurrounding("<", ">")
}
