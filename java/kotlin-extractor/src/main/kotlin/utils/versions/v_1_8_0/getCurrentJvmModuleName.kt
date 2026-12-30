package com.github.codeql.utils.versions

import org.jetbrains.kotlin.backend.common.extensions.IrPluginContext
import org.jetbrains.kotlin.codegen.JvmCodegenUtil
import org.jetbrains.kotlin.ir.ObsoleteDescriptorBasedAPI
import org.jetbrains.kotlin.ir.declarations.IrModuleFragment

@OptIn(ObsoleteDescriptorBasedAPI::class)
@Suppress("UNUSED_PARAMETER")
fun getCurrentJvmModuleName(
    pluginContext: IrPluginContext,
    moduleFragment: IrModuleFragment
): String =
    JvmCodegenUtil.getModuleName(pluginContext.moduleDescriptor)
