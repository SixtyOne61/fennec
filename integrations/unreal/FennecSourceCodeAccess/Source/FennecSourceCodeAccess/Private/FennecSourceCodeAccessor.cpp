// Part of Fennec (MIT OR Apache-2.0).
#include "FennecSourceCodeAccessor.h"

#include "HAL/PlatformMisc.h"
#include "HAL/PlatformProcess.h"
#include "Misc/Paths.h"

#include "Windows/AllowWindowsPlatformTypes.h"
#include "Windows/WindowsHWrapper.h"
#include "Windows/HideWindowsPlatformTypes.h"

DEFINE_LOG_CATEGORY_STATIC(LogFennecAccessor, Log, All);

#define LOCTEXT_NAMESPACE "FennecSourceCodeAccessor"

namespace
{
	/** Absolute, with the separators of Windows, quoted. */
	FString QuotedPath(const FString& Path)
	{
		FString Full = FPaths::ConvertRelativePathToFull(Path);
		FPaths::MakePlatformFilename(Full);
		return FString::Printf(TEXT("\"%s\""), *Full);
	}
}

void FFennecSourceCodeAccessor::Startup()
{
	if (FPaths::IsProjectFilePathSet())
	{
		ProjectFile = FPaths::ConvertRelativePathToFull(FPaths::GetProjectFilePath());
	}
	RefreshAvailability();
	UE_LOG(LogFennecAccessor, Log, TEXT("Fennec: %s"), Executable.IsEmpty() ? TEXT("not installed") : *Executable);
}

void FFennecSourceCodeAccessor::RefreshAvailability()
{
	Executable.Reset();
	// Written by Fennec's installer, with the quotes.
	FString Folder;
	if (FWindowsPlatformMisc::QueryRegKey(HKEY_CURRENT_USER, TEXT("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Fennec"), TEXT("InstallLocation"), Folder))
	{
		const FString Candidate = FPaths::Combine(Folder.TrimQuotes(), TEXT("fennec.exe"));
		if (FPaths::FileExists(Candidate))
		{
			Executable = Candidate;
		}
	}
}

bool FFennecSourceCodeAccessor::CanAccessSourceCode() const
{
	return !Executable.IsEmpty();
}

FName FFennecSourceCodeAccessor::GetFName() const
{
	return FName("Fennec");
}

FText FFennecSourceCodeAccessor::GetNameText() const
{
	return LOCTEXT("DisplayName", "Fennec");
}

FText FFennecSourceCodeAccessor::GetDescriptionText() const
{
	return LOCTEXT("DisplayDesc", "Open source code files in Fennec");
}

bool FFennecSourceCodeAccessor::OpenSolution()
{
	return !ProjectFile.IsEmpty() && Launch(QuotedPath(ProjectFile));
}

bool FFennecSourceCodeAccessor::OpenSolutionAtPath(const FString& InSolutionPath)
{
	// Unreal gives a .uproject, a solution, or the path of a solution without
	// its extension: the folder is enough for Fennec to find the project.
	FString Path = InSolutionPath;
	if (!FPaths::FileExists(Path) && !FPaths::DirectoryExists(Path))
	{
		Path = FPaths::GetPath(Path);
	}
	else if (FPaths::GetExtension(Path) == TEXT("sln"))
	{
		Path = FPaths::GetPath(Path);
	}
	return Launch(QuotedPath(Path));
}

bool FFennecSourceCodeAccessor::DoesSolutionExist() const
{
	// Fennec opens the .uproject: no solution to generate first.
	return FPaths::FileExists(ProjectFile);
}

bool FFennecSourceCodeAccessor::OpenFileAtLine(const FString& FullPath, int32 LineNumber, int32 ColumnNumber)
{
	return Launch(ProjectArgument() + FString::Printf(TEXT("--line %d --column %d %s"),
		FMath::Max(1, LineNumber), FMath::Max(1, ColumnNumber), *QuotedPath(FullPath)));
}

bool FFennecSourceCodeAccessor::OpenSourceFiles(const TArray<FString>& AbsoluteSourcePaths)
{
	if (AbsoluteSourcePaths.IsEmpty())
	{
		return false;
	}
	FString Arguments = ProjectArgument();
	for (const FString& Path : AbsoluteSourcePaths)
	{
		Arguments += QuotedPath(Path) + TEXT(" ");
	}
	return Launch(Arguments);
}

bool FFennecSourceCodeAccessor::AddSourceFiles(const TArray<FString>& AbsoluteSourcePaths, const TArray<FString>& AvailableModules)
{
	// Fennec watches the project's folders.
	return true;
}

bool FFennecSourceCodeAccessor::SaveAllOpenDocuments() const
{
	return true;
}

FString FFennecSourceCodeAccessor::ProjectArgument() const
{
	return ProjectFile.IsEmpty() ? FString() : FString::Printf(TEXT("--project %s "), *QuotedPath(ProjectFile));
}

bool FFennecSourceCodeAccessor::Launch(const FString& Arguments) const
{
	if (Executable.IsEmpty())
	{
		return false;
	}
	UE_LOG(LogFennecAccessor, Verbose, TEXT("%s %s"), *Executable, *Arguments);
	FProcHandle Process = FPlatformProcess::CreateProc(*Executable, *Arguments, true, false, false, nullptr, 0, nullptr, nullptr);
	const bool bStarted = Process.IsValid();
	FPlatformProcess::CloseProc(Process);
	return bStarted;
}

#undef LOCTEXT_NAMESPACE
