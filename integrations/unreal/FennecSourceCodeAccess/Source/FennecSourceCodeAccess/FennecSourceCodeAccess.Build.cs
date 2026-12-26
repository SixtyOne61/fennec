// Part of Fennec (MIT OR Apache-2.0).
using UnrealBuildTool;

public class FennecSourceCodeAccess : ModuleRules
{
	public FennecSourceCodeAccess(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PrivateDependencyModuleNames.AddRange(new string[] { "Core", "SourceCodeAccess" });
	}
}
