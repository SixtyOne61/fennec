// Part of Fennec (MIT OR Apache-2.0).
#pragma once

#include "CoreMinimal.h"
#include "ISourceCodeAccessor.h"

/** Opens source code in Fennec, a read-only viewer: there is never a document to save. */
class FFennecSourceCodeAccessor : public ISourceCodeAccessor
{
public:
	/** Call on the game thread: keeps the project's path for the other threads. */
	void Startup();

	virtual void RefreshAvailability() override;
	virtual bool CanAccessSourceCode() const override;
	virtual FName GetFName() const override;
	virtual FText GetNameText() const override;
	virtual FText GetDescriptionText() const override;
	virtual bool OpenSolution() override;
	virtual bool OpenSolutionAtPath(const FString& InSolutionPath) override;
	virtual bool DoesSolutionExist() const override;
	virtual bool OpenFileAtLine(const FString& FullPath, int32 LineNumber, int32 ColumnNumber = 0) override;
	virtual bool OpenSourceFiles(const TArray<FString>& AbsoluteSourcePaths) override;
	virtual bool AddSourceFiles(const TArray<FString>& AbsoluteSourcePaths, const TArray<FString>& AvailableModules) override;
	virtual bool SaveAllOpenDocuments() const override;
	virtual void Tick(const float DeltaTime) override {}

private:
	bool Launch(const FString& Arguments) const;
	/** `--project "<uproject>" `, empty when no project is open. */
	FString ProjectArgument() const;

	/** fennec.exe, empty when Fennec is not installed. */
	FString Executable;
	/** The open .uproject, absolute. */
	FString ProjectFile;
};
