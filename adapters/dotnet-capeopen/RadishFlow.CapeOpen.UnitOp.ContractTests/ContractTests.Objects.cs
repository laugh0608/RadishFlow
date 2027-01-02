using RadishFlow.CapeOpen.Interop.Common;
using RadishFlow.CapeOpen.Interop.Errors;
using RadishFlow.CapeOpen.Interop.Parameters;
using RadishFlow.CapeOpen.Interop.Unit;
using RadishFlow.CapeOpen.UnitOp.Placeholders;
using RadishFlow.CapeOpen.UnitOp.Results;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;

internal static partial class ContractTests
{
    public static void Collections_ExposeStableLookupAndRejectInvalidSelectors(ContractTestContext context)
    {
        context.Initialize();

        ContractAssert.Equal(4, context.ParameterCollection.Count(), "Parameter collection Count() should remain stable.");
        ContractAssert.Equal(2, context.PortCollection.Count(), "Port collection Count() should remain stable.");
        ContractAssert.Equal(4, context.UnitOperation.Parameters.Count, "Parameter collection IReadOnlyList.Count should stay aligned with ICapeCollection.Count().");
        ContractAssert.Equal(2, context.UnitOperation.Ports.Count, "Port collection IReadOnlyList.Count should stay aligned with ICapeCollection.Count().");
        ContractAssert.Equal(UnitOperationParameterCatalog.CollectionDefinition.Name, context.UnitOperation.Parameters.ComponentName, "Parameter collection name should come from the frozen collection definition.");
        ContractAssert.Equal(UnitOperationParameterCatalog.CollectionDefinition.Description, context.UnitOperation.Parameters.ComponentDescription, "Parameter collection description should come from the frozen collection definition.");
        ContractAssert.Equal(UnitOperationPortCatalog.CollectionDefinition.Name, context.UnitOperation.Ports.ComponentName, "Port collection name should come from the frozen collection definition.");
        ContractAssert.Equal(UnitOperationPortCatalog.CollectionDefinition.Description, context.UnitOperation.Ports.ComponentDescription, "Port collection description should come from the frozen collection definition.");
        ContractAssert.SequenceEqual(
            UnitOperationParameterCatalog.OrderedNames,
            context.UnitOperation.Parameters.Select(static parameter => parameter.ComponentName),
            "Parameter collection order should match the frozen public catalog.");
        ContractAssert.SequenceEqual(
            UnitOperationPortCatalog.OrderedNames,
            context.UnitOperation.Ports.Select(static port => port.ComponentName),
            "Port collection order should match the frozen public catalog.");
        ContractAssert.True(context.UnitOperation.Parameters.ContainsName(UnitOperationParameterCatalog.FlowsheetJson.Name), "Typed parameter collection should report known canonical names.");
        ContractAssert.True(context.UnitOperation.Ports.ContainsName(UnitOperationPortCatalog.Product.Name), "Typed port collection should report known canonical names.");
        ContractAssert.False(context.UnitOperation.Parameters.ContainsName("missing-parameter"), "Typed parameter collection should reject unknown names.");
        ContractAssert.True(
            context.UnitOperation.Parameters.TryGetByName("flowsheet json", out var typedFlowsheetParameter) &&
            ReferenceEquals(context.FlowsheetParameter, typedFlowsheetParameter),
            "Typed parameter collection should support case-insensitive lookup.");
        ContractAssert.True(
            context.UnitOperation.Ports.TryGetByName("product", out var typedProductPort) &&
            ReferenceEquals(context.ProductPort, typedProductPort),
            "Typed port collection should support case-insensitive lookup.");
        ContractAssert.False(
            context.UnitOperation.Parameters.TryGetByName("   ", out var blankParameterLookup) &&
            blankParameterLookup is not null,
            "Typed parameter collection should reject blank lookup names.");
        ContractAssert.SameReference(
            context.PayloadPathParameter,
            context.UnitOperation.Parameters.GetByOneBasedIndex(4),
            "Typed parameter collection should support 1-based numeric lookup.");
        ContractAssert.SameReference(
            context.ProductPort,
            context.UnitOperation.Ports.GetByName(UnitOperationPortCatalog.Product.Name),
            "Typed port collection should support canonical name lookup.");
        foreach (var parameter in context.UnitOperation.Parameters)
        {
            var definition = UnitOperationParameterCatalog.GetByName(parameter.ComponentName);
            ContractAssert.Equal(definition.Description, parameter.ComponentDescription, "Runtime parameter description should match the frozen catalog definition.");
            ContractAssert.Equal(definition.IsRequired, parameter.IsRequired, "Runtime parameter required flag should match the frozen catalog definition.");
            ContractAssert.Equal(definition.ValueKind, parameter.ValueKind, "Runtime parameter value kind should match the frozen catalog definition.");
            ContractAssert.Equal(definition.AllowsEmptyValue, parameter.AllowsEmptyValue, "Runtime parameter allow-empty flag should match the frozen catalog definition.");
            ContractAssert.Equal(definition.RequiredCompanionParameterName, parameter.RequiredCompanionParameterName, "Runtime parameter companion contract should match the frozen catalog definition.");
            ContractAssert.Equal(definition.Mode, parameter.Mode, "Runtime parameter mode should match the frozen catalog definition.");
            ContractAssert.Equal(definition.DefaultValue, parameter.DefaultValue, "Runtime parameter default value should match the frozen catalog definition.");
            var specification = (ICapeParameterSpec)parameter.Specification;
            ContractAssert.Equal(definition.SpecificationType, specification.Type, "Runtime parameter spec type should match the frozen catalog definition.");
            ContractAssert.SequenceEqual(definition.SpecificationDimensionality, specification.Dimensionality, "Runtime parameter dimensionality should match the frozen catalog definition.");
            if (definition.SpecificationType == CapeParamType.CAPE_OPTION)
            {
                var optionSpecification = (ICapeOptionParameterSpec)parameter.Specification;
                ContractAssert.Equal(definition.DefaultValue ?? string.Empty, optionSpecification.DefaultValue, "Option parameter spec default value should be non-null for COM hosts.");
                ContractAssert.False(optionSpecification.RestrictedToList, "MVP option parameter specs should accept unrestricted strings.");
                ContractAssert.SequenceEqual(Array.Empty<string>(), (string[])optionSpecification.OptionList, "Unrestricted option parameter specs should expose an empty option list.");
                var optionValidationMessage = string.Empty;
                ContractAssert.True(optionSpecification.Validate("candidate", ref optionValidationMessage), "Unrestricted option specs should accept arbitrary string candidates.");
            }
        }

        foreach (var port in context.UnitOperation.Ports)
        {
            var definition = UnitOperationPortCatalog.GetByName(port.ComponentName);
            ContractAssert.Equal(definition.Description, port.ComponentDescription, "Runtime port description should match the frozen catalog definition.");
            ContractAssert.Equal(definition.Direction, port.direction, "Runtime port direction should match the frozen catalog definition.");
            ContractAssert.Equal(definition.PortType, port.portType, "Runtime port type should match the frozen catalog definition.");
            ContractAssert.Equal(definition.IsRequired, port.IsRequired, "Runtime port required flag should match the frozen catalog definition.");
        }

        ContractAssert.SameReference(
            context.FlowsheetParameter,
            context.ParameterCollection.Item(1),
            "Parameter collection should support 1-based numeric lookup.");
        var dwsimStyleParameter = context.ParameterCollection.Item(1);
        var dwsimStyleIdentification = (ICapeIdentification)dwsimStyleParameter;
        var dwsimStyleSpecification = (ICapeParameterSpec)dwsimStyleParameter;
        var dwsimStyleOptionSpecification = (ICapeOptionParameterSpec)dwsimStyleParameter;
        var dwsimStyleCapeParameter = (ICapeParameter)dwsimStyleParameter;
        ContractAssert.Equal(
            UnitOperationParameterCatalog.FlowsheetJson.Name,
            dwsimStyleIdentification.ComponentName,
            "DWSIM-style parameter enumeration should read ICapeIdentification from the Item(i) result itself.");
        ContractAssert.Equal(
            UnitOperationParameterCatalog.FlowsheetJson.SpecificationType,
            dwsimStyleSpecification.Type,
            "DWSIM-style parameter enumeration should read ICapeParameterSpec from the Item(i) result itself.");
        ContractAssert.False(
            dwsimStyleOptionSpecification.RestrictedToList,
            "DWSIM-style option parameter inspection should read ICapeOptionParameterSpec from the Item(i) result itself.");
        ContractAssert.Equal(
            UnitOperationParameterCatalog.FlowsheetJson.Mode,
            dwsimStyleCapeParameter.Mode,
            "DWSIM-style parameter enumeration should read ICapeParameter from the Item(i) result itself.");
        ContractAssert.SameReference(
            context.PayloadPathParameter,
            context.ParameterCollection.Item(4.0d),
            "Parameter collection should accept whole-number floating selectors from COM callers.");
        ContractAssert.SameReference(
            context.ProductPort,
            context.PortCollection.Item("Product"),
            "Port collection should support case-insensitive name lookup.");

        var blankNameError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => context.ParameterCollection.Item("   "),
            "Blank collection names should be rejected.");
        ContractAssert.Contains(blankNameError.Description, "requires a non-empty component name", "Blank collection names should produce a clear validation message.");

        var outOfRangeError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => context.PortCollection.Item(0),
            "Out-of-range collection selectors should be rejected.");
        ContractAssert.Contains(outOfRangeError.Description, "out of range", "Out-of-range collection selectors should mention the stable 1-based bounds.");

        var fractionalError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => context.ParameterCollection.Item(1.5d),
            "Fractional collection selectors should be rejected.");
        ContractAssert.Contains(fractionalError.Description, "1-based integer index", "Fractional selectors should keep the collection contract explicit.");

        var collectionMutationError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => ((ICapeIdentification)context.UnitOperation.Parameters).ComponentName = "Mutable Parameters",
            "Collection identification should remain immutable in the MVP runtime.");
        ContractAssert.Contains(collectionMutationError.Description, "does not allow ComponentName mutation", "Collection immutability failures should stay explicit.");
        var typedMissingParameterError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => context.UnitOperation.Parameters.GetByName("missing-parameter"),
            "Typed parameter collection should reject unknown names.");
        ContractAssert.Contains(typedMissingParameterError.Description, "does not contain an item named", "Typed parameter collection missing-name failures should stay explicit.");
        var typedOutOfRangePortError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => context.UnitOperation.Ports.GetByOneBasedIndex(0),
            "Typed port collection should reject out-of-range indices.");
        ContractAssert.Contains(typedOutOfRangePortError.Description, "out of range", "Typed port collection out-of-range failures should stay explicit.");

        ContractAssert.True(
            UnitOperationParameterCatalog.TryGetByName("flowsheet json", out var flowsheetDefinition) &&
            ReferenceEquals(UnitOperationParameterCatalog.FlowsheetJson, flowsheetDefinition),
            "Parameter catalog should support case-insensitive lookup.");
        ContractAssert.Equal(
            nameof(RadishFlowCapeOpenUnitOperation.LoadFlowsheetJson),
            UnitOperationParameterCatalog.FlowsheetJson.ConfigurationOperationName,
            "Flowsheet parameter should point hosts back to LoadFlowsheetJson().");
        ContractAssert.Equal(
            nameof(RadishFlowCapeOpenUnitOperation.SelectPropertyPackage),
            UnitOperationParameterCatalog.PropertyPackageId.ConfigurationOperationName,
            "Package id parameter should point hosts back to SelectPropertyPackage().");
        ContractAssert.Equal(
            nameof(RadishFlowCapeOpenUnitOperation.LoadPropertyPackageFiles),
            UnitOperationParameterCatalog.PropertyPackageManifestPath.ConfigurationOperationName,
            "Manifest parameter should point hosts back to LoadPropertyPackageFiles().");
        ContractAssert.Equal(
            UnitOperationParameterCatalog.PropertyPackageManifestPath.ConfigurationOperationName,
            UnitOperationParameterCatalog.PropertyPackagePayloadPath.ConfigurationOperationName,
            "Companion parameters should share the same configuration operation.");
        ContractAssert.True(
            UnitOperationPortCatalog.TryGetByName("product", out var productDefinition) &&
            ReferenceEquals(UnitOperationPortCatalog.Product, productDefinition),
            "Port catalog should support case-insensitive lookup.");
        ContractAssert.Equal(
            nameof(RadishFlowCapeOpenUnitOperation.SetPortConnected),
            UnitOperationPortCatalog.Feed.ConnectionOperationName,
            "Feed port should point hosts back to SetPortConnected().");
        ContractAssert.Equal(
            UnitOperationPortCatalog.Feed.ConnectionOperationName,
            UnitOperationPortCatalog.Product.ConnectionOperationName,
            "Required ports should share the same connection operation in the current MVP runtime.");
        ContractAssert.Equal(
            UnitOperationPortBoundaryMaterialRole.BoundaryInputs,
            UnitOperationPortCatalog.Feed.BoundaryMaterialRole,
            "Feed port should freeze the boundary-input material role.");
        ContractAssert.Equal(
            UnitOperationPortBoundaryMaterialRole.BoundaryOutputs,
            UnitOperationPortCatalog.Product.BoundaryMaterialRole,
            "Product port should freeze the boundary-output material role.");
        var missingParameterDefinitionError = ContractAssert.Throws<ArgumentException>(
            () => UnitOperationParameterCatalog.GetByName("missing-parameter"),
            "Unknown parameter definitions should be rejected by the catalog.");
        ContractAssert.Contains(missingParameterDefinitionError.Message, "Unknown unit operation parameter definition", "Missing parameter definition failures should stay explicit.");
        var missingPortDefinitionError = ContractAssert.Throws<ArgumentException>(
            () => UnitOperationPortCatalog.GetByName("missing-port"),
            "Unknown port definitions should be rejected by the catalog.");
        ContractAssert.Contains(missingPortDefinitionError.Message, "Unknown unit operation port definition", "Missing port definition failures should stay explicit.");
    }

    public static void Parameters_ResetValidationStateAndFreezeMetadata(ContractTestContext context)
    {
        context.Initialize();

        var specification = (ICapeParameterSpec)context.ManifestPathParameter.Specification;
        ContractAssert.NotSameReference(context.ManifestPathParameter, specification, "Specification should no longer alias the parameter instance.");
        ContractAssert.SameReference(specification, context.ManifestPathParameter.Specification, "Specification should remain a stable object across repeated reads.");
        ContractAssert.Equal(CapeParamType.CAPE_OPTION, specification.Type, "Manifest parameter spec should expose CAPE_OPTION.");
        ContractAssert.Equal(0, specification.Dimensionality.Length, "Manifest parameter spec should expose empty dimensionality for option values.");
        ContractAssert.Equal(CapeParamMode.CAPE_INPUT, context.ManifestPathParameter.Mode, "Manifest parameter should keep its frozen input mode.");
        context.ManifestPathParameter.Mode = CapeParamMode.CAPE_INPUT;

        var modeMutationError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => context.ManifestPathParameter.Mode = CapeParamMode.CAPE_OUTPUT,
            "Parameter mode mutation should be rejected in the MVP runtime.");
        ContractAssert.Contains(modeMutationError.Description, "does not allow Mode mutation", "Parameter mode mutation failures should stay explicit.");

        context.ManifestPathParameter.value = context.ManifestPath;
        var message = string.Empty;
        var valid = context.ManifestPathParameter.Validate(ref message);

        ContractAssert.True(valid, "Configured manifest path parameter should validate.");
        ContractAssert.Equal(CapeValidationStatus.Valid, context.ManifestPathParameter.ValStatus, "Successful parameter validation should set ValStatus to Valid.");
        ContractAssert.True(context.ManifestPathParameter.IsConfigured, "Configured manifest path should report IsConfigured.");
        ContractAssert.Equal(context.ManifestPath, context.ManifestPathParameter.Value, "Configured manifest path should round-trip through Value.");

        context.ManifestPathParameter.Reset();

        ContractAssert.Equal(CapeValidationStatus.NotValidated, context.ManifestPathParameter.ValStatus, "Reset() should always return parameter validation state to NotValidated.");
        ContractAssert.False(context.ManifestPathParameter.IsConfigured, "Reset() should restore the default unconfigured state for optional parameters.");
        ContractAssert.Null(context.ManifestPathParameter.Value, "Reset() should restore the default null value for optional parameters.");

        var parameterMutationError = ContractAssert.Throws<CapeInvalidArgumentException>(
            () => ((ICapeIdentification)context.ManifestPathParameter).ComponentDescription = "Mutated manifest parameter",
            "Parameter identification should remain immutable.");
        ContractAssert.Contains(parameterMutationError.Description, "does not allow ComponentDescription mutation", "Parameter immutability failures should stay explicit.");

        context.UnitOperation.Terminate();

        var postTerminateValueError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => _ = context.ManifestPathParameter.Value,
            "Value access after Terminate() should be blocked.");
        ContractAssert.Contains(postTerminateValueError.Description, "Terminate has already been called", "Post-terminate Value access should preserve lifecycle guidance.");

        var postTerminateConfiguredError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => _ = context.ManifestPathParameter.IsConfigured,
            "IsConfigured access after Terminate() should be blocked.");
        ContractAssert.Contains(postTerminateConfiguredError.Description, "Terminate has already been called", "Post-terminate IsConfigured access should preserve lifecycle guidance.");

        var postTerminateSpecError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => _ = specification.Type,
            "Specification access after Terminate() should remain lifecycle-guarded.");
        ContractAssert.Contains(postTerminateSpecError.Description, "Terminate has already been called", "Post-terminate spec access should preserve lifecycle guidance.");
    }

    public static void ObjectDefinitionSnapshot_ExposesFrozenCatalogShape()
    {
        var snapshot = UnitOperationHostObjectDefinitionReader.Read();

        ContractAssert.Equal(UnitOperationParameterCatalog.CollectionDefinition.Name, snapshot.ParameterCollection.Name, "Object definition snapshot should preserve parameter collection name.");
        ContractAssert.Equal(UnitOperationParameterCatalog.CollectionDefinition.Description, snapshot.ParameterCollection.Description, "Object definition snapshot should preserve parameter collection description.");
        ContractAssert.Equal(UnitOperationPortCatalog.CollectionDefinition.Name, snapshot.PortCollection.Name, "Object definition snapshot should preserve port collection name.");
        ContractAssert.Equal(UnitOperationPortCatalog.CollectionDefinition.Description, snapshot.PortCollection.Description, "Object definition snapshot should preserve port collection description.");
        ContractAssert.Equal(4, snapshot.ParameterCollection.Count, "Object definition snapshot should expose parameter collection count.");
        ContractAssert.Equal(2, snapshot.PortCollection.Count, "Object definition snapshot should expose port collection count.");
        ContractAssert.SequenceEqual(UnitOperationParameterCatalog.OrderedNames, snapshot.ParameterEntries.Select(static entry => entry.Name), "Object definition snapshot should expose parameter entries in catalog order.");
        ContractAssert.SequenceEqual(UnitOperationPortCatalog.OrderedNames, snapshot.PortEntries.Select(static entry => entry.Name), "Object definition snapshot should expose port entries in catalog order.");

        var flowsheet = snapshot.GetParameter(UnitOperationParameterCatalog.FlowsheetJson.Name);
        ContractAssert.SameReference(flowsheet, snapshot.ParameterCollection.GetEntry(UnitOperationParameterCatalog.FlowsheetJson.Name), "Object definition parameter collection lookup should return the same entry instance.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.Description, flowsheet.Description, "Object definition snapshot should preserve parameter description.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.IsRequired, flowsheet.IsRequired, "Object definition snapshot should preserve parameter required flag.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.ValueKind, flowsheet.ValueKind, "Object definition snapshot should preserve parameter value kind.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.AllowsEmptyValue, flowsheet.AllowsEmptyValue, "Object definition snapshot should preserve parameter allow-empty flag.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.ConfigurationOperationName, flowsheet.ConfigurationOperationName, "Object definition snapshot should preserve parameter configuration operation.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.Mode, flowsheet.Mode, "Object definition snapshot should preserve parameter mode.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.DefaultValue, flowsheet.DefaultValue, "Object definition snapshot should preserve parameter default value.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.SpecificationType, flowsheet.SpecificationType, "Object definition snapshot should preserve parameter spec type.");
        ContractAssert.SequenceEqual(UnitOperationParameterCatalog.FlowsheetJson.SpecificationDimensionality, flowsheet.SpecificationDimensionality, "Object definition snapshot should preserve parameter spec dimensionality.");
        ContractAssert.True(flowsheet.Capabilities.CanWriteValue, "Object definition parameter should expose value write capability.");
        ContractAssert.True(flowsheet.Capabilities.CanResetValue, "Object definition parameter should expose reset capability.");
        ContractAssert.False(flowsheet.Capabilities.CanMutateMode, "Object definition parameter should expose immutable mode capability.");
        ContractAssert.False(flowsheet.Capabilities.CanMutateIdentity, "Object definition parameter should expose immutable identity capability.");

        var product = snapshot.GetPort(UnitOperationPortCatalog.Product.Name);
        ContractAssert.SameReference(product, snapshot.PortCollection.GetEntry(UnitOperationPortCatalog.Product.Name), "Object definition port collection lookup should return the same entry instance.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.Description, product.Description, "Object definition snapshot should preserve port description.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.IsRequired, product.IsRequired, "Object definition snapshot should preserve port required flag.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.Direction, product.Direction, "Object definition snapshot should preserve port direction.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.PortType, product.PortType, "Object definition snapshot should preserve port type.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.ConnectionOperationName, product.ConnectionOperationName, "Object definition snapshot should preserve port connection operation.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.BoundaryMaterialRole, product.BoundaryMaterialRole, "Object definition snapshot should preserve port boundary-material role.");
        ContractAssert.True(product.Capabilities.CanConnect, "Object definition port should expose connect capability.");
        ContractAssert.True(product.Capabilities.CanDisconnect, "Object definition port should expose disconnect capability.");
        ContractAssert.False(product.Capabilities.CanReplaceConnectionWithoutDisconnect, "Object definition port should expose explicit-disconnect replacement capability.");
        ContractAssert.False(product.Capabilities.CanMutateIdentity, "Object definition port should expose immutable identity capability.");

        var missingParameterError = ContractAssert.Throws<ArgumentException>(
            () => snapshot.ParameterCollection.GetEntry("missing-parameter"),
            "Unknown object definition parameter lookups should be rejected.");
        ContractAssert.Contains(missingParameterError.Message, "Unknown unit operation host parameter definition", "Missing object definition parameter failures should stay explicit.");
        var missingPortError = ContractAssert.Throws<ArgumentException>(
            () => snapshot.PortCollection.GetEntry("missing-port"),
            "Unknown object definition port lookups should be rejected.");
        ContractAssert.Contains(missingPortError.Message, "Unknown unit operation host port definition", "Missing object definition port failures should stay explicit.");
    }

    public static void ObjectRuntimeSnapshot_ExposesFrozenObjectMetadata(ContractTestContext context)
    {
        var constructedSnapshot = context.ReadObjectRuntime();
        ContractAssert.Equal(UnitOperationHostObjectRuntimeState.Constructed, constructedSnapshot.LifecycleState, "Object runtime snapshot should preserve constructed lifecycle state.");
        ContractAssert.Equal(UnitOperationParameterCatalog.CollectionDefinition.Name, constructedSnapshot.ParameterCollection.Name, "Object runtime snapshot should preserve parameter collection name.");
        ContractAssert.Equal(UnitOperationParameterCatalog.CollectionDefinition.Description, constructedSnapshot.ParameterCollection.Description, "Object runtime snapshot should preserve parameter collection description.");
        ContractAssert.Equal(UnitOperationPortCatalog.CollectionDefinition.Name, constructedSnapshot.PortCollection.Name, "Object runtime snapshot should preserve port collection name.");
        ContractAssert.Equal(UnitOperationPortCatalog.CollectionDefinition.Description, constructedSnapshot.PortCollection.Description, "Object runtime snapshot should preserve port collection description.");
        ContractAssert.Equal(4, constructedSnapshot.ParameterCollection.Count, "Object runtime snapshot should expose parameter collection count.");
        ContractAssert.Equal(2, constructedSnapshot.PortCollection.Count, "Object runtime snapshot should expose port collection count.");
        ContractAssert.Equal(4, constructedSnapshot.ParameterEntries.Count, "Object runtime snapshot should expose parameter entries in frozen catalog order.");
        ContractAssert.Equal(2, constructedSnapshot.PortEntries.Count, "Object runtime snapshot should expose port entries in frozen catalog order.");

        var constructedFlowsheet = constructedSnapshot.GetParameter(UnitOperationParameterCatalog.FlowsheetJson.Name);
        ContractAssert.SameReference(constructedFlowsheet, constructedSnapshot.ParameterCollection.GetEntry(UnitOperationParameterCatalog.FlowsheetJson.Name), "Object runtime parameter collection lookup should return the same entry instance.");
        ContractAssert.False(constructedFlowsheet.IsConfigured, "Constructed flowsheet parameter should start unconfigured in runtime snapshot.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.Mode, constructedFlowsheet.Mode, "Runtime snapshot should preserve parameter mode.");
        ContractAssert.Equal(UnitOperationParameterCatalog.FlowsheetJson.SpecificationType, constructedFlowsheet.SpecificationType, "Runtime snapshot should preserve parameter spec type.");
        ContractAssert.SequenceEqual(UnitOperationParameterCatalog.FlowsheetJson.SpecificationDimensionality, constructedFlowsheet.SpecificationDimensionality, "Runtime snapshot should preserve parameter spec dimensionality.");
        ContractAssert.True(constructedFlowsheet.Capabilities.CanWriteValue, "Runtime parameter should expose value write capability.");
        ContractAssert.True(constructedFlowsheet.Capabilities.CanResetValue, "Runtime parameter should expose reset capability.");
        ContractAssert.False(constructedFlowsheet.Capabilities.CanMutateMode, "Runtime parameter should expose immutable mode capability.");
        ContractAssert.False(constructedFlowsheet.Capabilities.CanMutateIdentity, "Runtime parameter should expose immutable identity capability.");

        var constructedProduct = constructedSnapshot.GetPort(UnitOperationPortCatalog.Product.Name);
        ContractAssert.SameReference(constructedProduct, constructedSnapshot.PortCollection.GetEntry(UnitOperationPortCatalog.Product.Name), "Object runtime port collection lookup should return the same entry instance.");
        ContractAssert.False(constructedProduct.IsConnected, "Constructed product port should start disconnected in runtime snapshot.");
        ContractAssert.Equal(UnitOperationPortCatalog.Product.BoundaryMaterialRole, constructedProduct.BoundaryMaterialRole, "Runtime snapshot should preserve port boundary-material role.");
        ContractAssert.True(constructedProduct.Capabilities.CanConnect, "Runtime port should expose connect capability.");
        ContractAssert.True(constructedProduct.Capabilities.CanDisconnect, "Runtime port should expose disconnect capability.");
        ContractAssert.False(constructedProduct.Capabilities.CanReplaceConnectionWithoutDisconnect, "Runtime port should expose explicit-disconnect replacement capability.");
        ContractAssert.False(constructedProduct.Capabilities.CanMutateIdentity, "Runtime port should expose immutable identity capability.");

        context.ConfigureMinimumValidInputs();

        var readySnapshot = context.ReadObjectRuntime();
        ContractAssert.Equal(UnitOperationHostObjectRuntimeState.Initialized, readySnapshot.LifecycleState, "Object runtime snapshot should preserve initialized lifecycle state.");
        ContractAssert.True(readySnapshot.GetParameter(UnitOperationParameterCatalog.FlowsheetJson.Name).IsConfigured, "Configured flowsheet parameter should appear configured in runtime snapshot.");
        ContractAssert.True(readySnapshot.GetParameter(UnitOperationParameterCatalog.PropertyPackageId.Name).IsConfigured, "Configured package parameter should appear configured in runtime snapshot.");
        ContractAssert.True(readySnapshot.GetPort(UnitOperationPortCatalog.Feed.Name).IsConnected, "Connected feed port should appear connected in runtime snapshot.");
        ContractAssert.True(readySnapshot.GetPort(UnitOperationPortCatalog.Product.Name).IsConnected, "Connected product port should appear connected in runtime snapshot.");

        context.UnitOperation.Terminate();

        var terminatedSnapshot = context.ReadObjectRuntime();
        ContractAssert.Equal(UnitOperationHostObjectRuntimeState.Terminated, terminatedSnapshot.LifecycleState, "Object runtime snapshot should preserve terminated lifecycle state.");
        ContractAssert.Equal(0, terminatedSnapshot.ParameterCollection.Count, "Terminated runtime snapshot should expose empty parameter collection.");
        ContractAssert.Equal(0, terminatedSnapshot.PortCollection.Count, "Terminated runtime snapshot should expose empty port collection.");
        ContractAssert.Equal(0, terminatedSnapshot.ParameterEntries.Count, "Terminated runtime snapshot should not bypass lifecycle guards to expose parameters.");
        ContractAssert.Equal(0, terminatedSnapshot.PortEntries.Count, "Terminated runtime snapshot should not bypass lifecycle guards to expose ports.");
    }

    public static void ObjectMutationDispatcher_AppliesCanonicalMutations(ContractTestContext context)
    {
        context.Initialize();

        var setParameterOutcome = UnitOperationHostObjectMutationDispatcher.SetParameterValue(
            context.UnitOperation,
            UnitOperationParameterCatalog.PropertyPackageId.Name,
            context.PackageId);
        AssertMutationOutcome(
            setParameterOutcome,
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationHostActionTargetKind.Parameter,
            UnitOperationParameterCatalog.PropertyPackageId.Name);
        ContractAssert.Equal(context.PackageId, context.PackageIdParameter.Value, "SetParameterValue mutation should write the target parameter value.");
        ContractAssert.True(context.PackageIdParameter.IsConfigured, "SetParameterValue mutation should configure the target parameter.");
        ContractAssert.Equal(CapeValidationStatus.NotValidated, context.UnitOperation.ValStatus, "SetParameterValue mutation should invalidate validation state.");

        var resetParameterOutcome = UnitOperationHostObjectMutationDispatcher.ResetParameter(
            context.UnitOperation,
            UnitOperationParameterCatalog.PropertyPackageId.Name);
        AssertMutationOutcome(
            resetParameterOutcome,
            UnitOperationHostObjectMutationKind.ResetParameter,
            UnitOperationHostActionTargetKind.Parameter,
            UnitOperationParameterCatalog.PropertyPackageId.Name);
        ContractAssert.Null(context.PackageIdParameter.Value, "ResetParameter mutation should restore the target parameter default value.");
        ContractAssert.False(context.PackageIdParameter.IsConfigured, "ResetParameter mutation should clear configured state for optional-null default values.");

        var connectPortOutcome = UnitOperationHostObjectMutationDispatcher.ConnectPort(
            context.UnitOperation,
            UnitOperationPortCatalog.Feed.Name,
            new ContractConnectedObject("Dispatcher Feed"));
        AssertMutationOutcome(
            connectPortOutcome,
            UnitOperationHostObjectMutationKind.ConnectPort,
            UnitOperationHostActionTargetKind.Port,
            UnitOperationPortCatalog.Feed.Name);
        ContractAssert.True(context.FeedPort.IsConnected, "ConnectPort mutation should connect the target port.");

        var replacementError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => UnitOperationHostObjectMutationDispatcher.ConnectPort(
                context.UnitOperation,
                UnitOperationPortCatalog.Feed.Name,
                new ContractConnectedObject("Replacement Dispatcher Feed")),
            "ConnectPort mutation should preserve explicit-disconnect replacement semantics.");
        ContractAssert.Contains(replacementError.Description, "Disconnect it before replacing", "ConnectPort replacement failures should preserve port guidance.");

        var disconnectPortOutcome = UnitOperationHostObjectMutationDispatcher.DisconnectPort(
            context.UnitOperation,
            UnitOperationPortCatalog.Feed.Name);
        AssertMutationOutcome(
            disconnectPortOutcome,
            UnitOperationHostObjectMutationKind.DisconnectPort,
            UnitOperationHostActionTargetKind.Port,
            UnitOperationPortCatalog.Feed.Name);
        ContractAssert.False(context.FeedPort.IsConnected, "DisconnectPort mutation should disconnect the target port.");

        context.UnitOperation.Terminate();

        var postTerminateMutationError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => UnitOperationHostObjectMutationDispatcher.SetParameterValue(
                context.UnitOperation,
                UnitOperationParameterCatalog.PropertyPackageId.Name,
                context.PackageId),
            "Object mutation dispatcher should preserve lifecycle guard after Terminate().");
        ContractAssert.Contains(postTerminateMutationError.Description, "Terminate has already been called", "Post-terminate mutation failures should preserve lifecycle guidance.");
    }

    public static void ObjectMutationDispatcher_DispatchesCanonicalBatch(ContractTestContext context)
    {
        context.Initialize();

        var batchResult = UnitOperationHostObjectMutationDispatcher.DispatchBatch(
            context.UnitOperation,
            [
                UnitOperationHostObjectMutationCommand.SetParameterValue(UnitOperationParameterCatalog.FlowsheetJson.Name, context.FlowsheetJsonText),
                UnitOperationHostObjectMutationCommand.SetParameterValue(UnitOperationParameterCatalog.PropertyPackageId.Name, context.PackageId),
                UnitOperationHostObjectMutationCommand.ConnectPort(UnitOperationPortCatalog.Feed.Name, new ContractConnectedObject("Batch Feed")),
                UnitOperationHostObjectMutationCommand.ConnectPort(UnitOperationPortCatalog.Product.Name, new ContractConnectedObject("Batch Product")),
            ]);

        ContractAssert.Equal(4, batchResult.AppliedCount, "Mutation batch should report the number of applied commands.");
        ContractAssert.Equal(4, batchResult.Outcomes.Count, "Mutation batch should preserve ordered outcomes.");
        ContractAssert.True(batchResult.InvalidatedValidation, "Mutation batch should report validation invalidation.");
        ContractAssert.True(batchResult.InvalidatedCalculationReport, "Mutation batch should report calculation report invalidation.");
        AssertMutationOutcome(
            batchResult.Outcomes[0],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationHostActionTargetKind.Parameter,
            UnitOperationParameterCatalog.FlowsheetJson.Name);
        AssertMutationOutcome(
            batchResult.Outcomes[1],
            UnitOperationHostObjectMutationKind.SetParameterValue,
            UnitOperationHostActionTargetKind.Parameter,
            UnitOperationParameterCatalog.PropertyPackageId.Name);
        AssertMutationOutcome(
            batchResult.Outcomes[2],
            UnitOperationHostObjectMutationKind.ConnectPort,
            UnitOperationHostActionTargetKind.Port,
            UnitOperationPortCatalog.Feed.Name);
        AssertMutationOutcome(
            batchResult.Outcomes[3],
            UnitOperationHostObjectMutationKind.ConnectPort,
            UnitOperationHostActionTargetKind.Port,
            UnitOperationPortCatalog.Product.Name);

        ContractAssert.True(context.FlowsheetParameter.IsConfigured, "Mutation batch should configure flowsheet parameter.");
        ContractAssert.True(context.PackageIdParameter.IsConfigured, "Mutation batch should configure package parameter.");
        ContractAssert.True(context.FeedPort.IsConnected, "Mutation batch should connect feed port.");
        ContractAssert.True(context.ProductPort.IsConnected, "Mutation batch should connect product port.");

        var readyConfiguration = context.ReadConfiguration();
        ContractAssert.Equal(UnitOperationHostConfigurationState.Ready, readyConfiguration.State, "Mutation batch should be able to produce a ready configuration state.");

        var batchFailureError = ContractAssert.Throws<CapeBadInvocationOrderException>(
            () => UnitOperationHostObjectMutationDispatcher.DispatchBatch(
                context.UnitOperation,
                [
                    UnitOperationHostObjectMutationCommand.ConnectPort(UnitOperationPortCatalog.Feed.Name, new ContractConnectedObject("Replacement Batch Feed")),
                ]),
            "Mutation batch should preserve command failure semantics.");
        ContractAssert.Contains(batchFailureError.Description, "Disconnect it before replacing", "Mutation batch failures should preserve connect replacement guidance.");
    }

    public static void ActionDefinitionCatalog_StaysAlignedWithIssueKinds(ContractTestContext context)
    {
        var expectedIssueKinds = Enum.GetValues<UnitOperationHostConfigurationIssueKind>();
        ContractAssert.SequenceEqual(
            expectedIssueKinds,
            UnitOperationHostActionDefinitionCatalog.OrderedDefinitions.Select(static definition => definition.IssueKind),
            "Action definition catalog should cover every host configuration issue kind in stable order.");

        foreach (var issueKind in expectedIssueKinds)
        {
            var definition = UnitOperationHostActionDefinitionCatalog.GetByIssueKind(issueKind);
            ContractAssert.Equal(issueKind, definition.IssueKind, "Action definition lookup should preserve issue kind.");
            ContractAssert.True(definition.GroupOrder >= 0, "Action definition should expose a non-negative group order.");
            ContractAssert.False(string.IsNullOrWhiteSpace(definition.GroupTitle), "Action definition should expose a non-empty group title.");
        }

        ContractAssert.Equal(UnitOperationHostActionGroupKind.Lifecycle, UnitOperationHostActionDefinitionCatalog.InitializeRequired.GroupKind, "InitializeRequired action should stay in Lifecycle group.");
        ContractAssert.Equal(UnitOperationHostActionTargetKind.Unit, UnitOperationHostActionDefinitionCatalog.InitializeRequired.TargetKind, "InitializeRequired action should target the unit.");
        ContractAssert.Equal("Lifecycle", UnitOperationHostActionDefinitionCatalog.InitializeRequired.GroupTitle, "InitializeRequired action should preserve Lifecycle title.");

        ContractAssert.Equal(UnitOperationHostActionGroupKind.Parameters, UnitOperationHostActionDefinitionCatalog.RequiredParameterMissing.GroupKind, "RequiredParameterMissing action should stay in Parameters group.");
        ContractAssert.Equal(UnitOperationHostActionTargetKind.Parameter, UnitOperationHostActionDefinitionCatalog.RequiredParameterMissing.TargetKind, "RequiredParameterMissing action should target parameters.");

        ContractAssert.Equal(UnitOperationHostActionGroupKind.Parameters, UnitOperationHostActionDefinitionCatalog.CompanionParameterMismatch.GroupKind, "CompanionParameterMismatch action should stay in Parameters group.");
        ContractAssert.Equal(UnitOperationHostActionTargetKind.Parameter, UnitOperationHostActionDefinitionCatalog.CompanionParameterMismatch.TargetKind, "CompanionParameterMismatch action should target parameters.");

        ContractAssert.Equal(UnitOperationHostActionGroupKind.Ports, UnitOperationHostActionDefinitionCatalog.RequiredPortDisconnected.GroupKind, "RequiredPortDisconnected action should stay in Ports group.");
        ContractAssert.Equal(UnitOperationHostActionTargetKind.Port, UnitOperationHostActionDefinitionCatalog.RequiredPortDisconnected.TargetKind, "RequiredPortDisconnected action should target ports.");

        ContractAssert.Equal(UnitOperationHostActionGroupKind.Terminal, UnitOperationHostActionDefinitionCatalog.Terminated.GroupKind, "Terminated action should stay in Terminal group.");
        ContractAssert.Equal(UnitOperationHostActionTargetKind.Unit, UnitOperationHostActionDefinitionCatalog.Terminated.TargetKind, "Terminated action should target the unit.");

        var missingDefinitionError = ContractAssert.Throws<ArgumentException>(
            () => UnitOperationHostActionDefinitionCatalog.GetByIssueKind((UnitOperationHostConfigurationIssueKind)999),
            "Unknown action definition lookups should be rejected.");
        ContractAssert.Contains(missingDefinitionError.Message, "Unknown unit operation host action definition", "Missing action definition failures should stay explicit.");
    }
}
