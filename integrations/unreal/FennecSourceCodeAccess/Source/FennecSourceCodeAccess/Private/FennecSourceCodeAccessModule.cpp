// Part of Fennec (MIT OR Apache-2.0).
#include "FennecSourceCodeAccessor.h"

#include "Features/IModularFeatures.h"
#include "Modules/ModuleManager.h"

class FFennecSourceCodeAccessModule : public IModuleInterface
{
public:
	virtual void StartupModule() override
	{
		Accessor.Startup();
		IModularFeatures::Get().RegisterModularFeature(TEXT("SourceCodeAccessor"), &Accessor);
	}

	virtual void ShutdownModule() override
	{
		IModularFeatures::Get().UnregisterModularFeature(TEXT("SourceCodeAccessor"), &Accessor);
	}

private:
	FFennecSourceCodeAccessor Accessor;
};

IMPLEMENT_MODULE(FFennecSourceCodeAccessModule, FennecSourceCodeAccess);
