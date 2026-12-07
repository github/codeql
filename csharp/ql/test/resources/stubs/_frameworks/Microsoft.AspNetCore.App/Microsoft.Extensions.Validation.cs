// This file contains auto-generated code.
// Generated from `Microsoft.Extensions.Validation, Version=11.0.0.0, Culture=neutral, PublicKeyToken=adb9793829ddae60`.
namespace Microsoft
{
    namespace Extensions
    {
        namespace DependencyInjection
        {
            public static partial class ValidationServiceCollectionExtensions
            {
                public static Microsoft.Extensions.DependencyInjection.IServiceCollection AddValidation(this Microsoft.Extensions.DependencyInjection.IServiceCollection services, System.Action<Microsoft.Extensions.Validation.ValidationOptions> configureOptions = default(System.Action<Microsoft.Extensions.Validation.ValidationOptions>)) => throw null;
            }
        }
        namespace Validation
        {
            public interface IValidatableInfoResolver
            {
                bool TryGetValidatableParameterInfo(System.Reflection.ParameterInfo parameterInfo, out Microsoft.Extensions.Validation.IValidatableParameterInfo validatableParameterInfo);
                bool TryGetValidatableTypeInfo(System.Type type, out Microsoft.Extensions.Validation.IValidatableTypeInfo validatableTypeInfo);
            }
            public interface IValidatableParameterInfo
            {
                void Validate(object value, Microsoft.Extensions.Validation.ValidateContext context);
                System.Threading.Tasks.Task ValidateAsync(object value, Microsoft.Extensions.Validation.ValidateContext context, System.Threading.CancellationToken cancellationToken);
            }
            public interface IValidatablePropertyInfo
            {
                void Validate(object containingObject, Microsoft.Extensions.Validation.ValidateContext context);
                System.Threading.Tasks.Task ValidateAsync(object containingObject, Microsoft.Extensions.Validation.ValidateContext context, System.Threading.CancellationToken cancellationToken);
            }
            public interface IValidatableTypeInfo
            {
                bool TryFindProperty(string propertyName, Microsoft.Extensions.Validation.ValidationOptions validationOptions, out Microsoft.Extensions.Validation.IValidatablePropertyInfo validatablePropertyInfo);
                void Validate(object value, Microsoft.Extensions.Validation.ValidateContext context);
                System.Threading.Tasks.Task ValidateAsync(object value, Microsoft.Extensions.Validation.ValidateContext context, System.Threading.CancellationToken cancellationToken);
            }
            [System.AttributeUsage((System.AttributeTargets)2180, AllowMultiple = false, Inherited = true)]
            public sealed class SkipValidationAttribute : System.Attribute
            {
                public SkipValidationAttribute() => throw null;
            }
            [System.AttributeUsage((System.AttributeTargets)4)]
            public sealed class ValidatableTypeAttribute : System.Attribute
            {
                public ValidatableTypeAttribute() => throw null;
            }
            public sealed class ValidateContext
            {
                public void AddValidationError(Microsoft.Extensions.Validation.ValidationError validationError) => throw null;
                public ValidateContext() => throw null;
                public int CurrentDepth { get => throw null; set { } }
                public string CurrentValidationPath { get => throw null; set { } }
                public System.IServiceProvider ServiceProvider { get => throw null; set { } }
                public System.Collections.Generic.IReadOnlyDictionary<string, System.Collections.Generic.IReadOnlyList<Microsoft.Extensions.Validation.ValidationError>> ValidationErrors { get => throw null; }
                public Microsoft.Extensions.Validation.ValidationOptions ValidationOptions { get => throw null; set { } }
            }
            public sealed class ValidationError
            {
                public object Container { get => throw null; set { } }
                public ValidationError() => throw null;
                public string ErrorMessage { get => throw null; set { } }
                public string Name { get => throw null; set { } }
                public string Path { get => throw null; set { } }
            }
            public class ValidationOptions
            {
                public ValidationOptions() => throw null;
                public System.Func<System.Type, Microsoft.Extensions.Localization.IStringLocalizerFactory, Microsoft.Extensions.Localization.IStringLocalizer> LocalizerProvider { get => throw null; set { } }
                public int MaxDepth { get => throw null; set { } }
                public System.Collections.Generic.IList<Microsoft.Extensions.Validation.IValidatableInfoResolver> Resolvers { get => throw null; }
                public bool TryGetValidatableParameterInfo(System.Reflection.ParameterInfo parameterInfo, out Microsoft.Extensions.Validation.IValidatableParameterInfo validatableInfo) => throw null;
                public bool TryGetValidatableTypeInfo(System.Type type, out Microsoft.Extensions.Validation.IValidatableTypeInfo validatableTypeInfo) => throw null;
            }
        }
    }
}
