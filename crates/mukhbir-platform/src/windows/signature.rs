//! Reads who signed a program, using only what is already on this computer.
//!
//! A signature is either inside the file, or in one of Windows' own lists, called catalogs.
//! Windows signs most of its own programs in the second way.

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::from_mut;

use mukhbir_core::Signature;
use windows::Win32::Foundation::{
    CERT_E_CHAINING, CERT_E_REVOKED, CERT_E_UNTRUSTEDCA, CERT_E_WRONG_USAGE, TRUST_E_BAD_DIGEST,
    TRUST_E_CERT_SIGNATURE, TRUST_E_EXPLICIT_DISTRUST, TRUST_E_SUBJECT_NOT_TRUSTED,
};
use windows::Win32::Foundation::{
    CERT_E_EXPIRED, CERT_E_UNTRUSTEDROOT, HANDLE, HWND, TRUST_E_NOSIGNATURE,
    TRUST_E_PROVIDER_UNKNOWN, TRUST_E_SUBJECT_FORM_UNKNOWN,
};
use windows::Win32::Security::Cryptography::Catalog::{
    CATALOG_INFO, CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2,
    CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext,
    CryptCATAdminReleaseContext, CryptCATCatalogInfoFromContext,
};
use windows::Win32::Security::Cryptography::{
    CERT_CONTEXT, CERT_NAME_ATTR_TYPE, CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW,
    szOID_ORGANIZATION_NAME,
};
use windows::Win32::Security::WinTrust::{
    WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_CATALOG_INFO, WINTRUST_DATA, WINTRUST_DATA_0,
    WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_CATALOG, WTD_CHOICE_FILE,
    WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
    WinVerifyTrust,
};
use windows::Win32::Storage::FileSystem::{
    FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandleEx,
};
use windows::core::{HRESULT, PCWSTR, w};

/// Changes whenever the file does. It includes the "change time", which programs can't set as
/// easily as the ordinary file dates. `None` when the file can't be opened.
pub fn stamp(path: &str) -> Option<String> {
    let file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut info = FILE_BASIC_INFO::default();
    // SAFETY: the file is open, and `info` is writable and has the size we pass.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileBasicInfo,
            from_mut(&mut info).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    }
    .ok()?;
    Some(format!("{size}|{}|{}", info.LastWriteTime, info.ChangeTime))
}

pub fn read(path: &str) -> Signature {
    let Ok(file) = File::open(path) else {
        return Signature::NotChecked;
    };
    let path = wide(Path::new(path));
    match in_file(&path, &file) {
        Err(code) if has_no_signature(code) => in_catalog(&path, &file),
        result => to_signature(result),
    }
}

type Verified = Result<Option<String>, HRESULT>;

fn to_signature(result: Verified) -> Signature {
    match result {
        Ok(Some(publisher)) => Signature::Signed { publisher },
        // Signed by nobody in particular is no better than not trusted.
        Ok(None) => Signature::Invalid,
        Err(code) if has_no_signature(code) => Signature::Unsigned,
        Err(code) if is_bad(code) => Signature::Invalid,
        Err(_) => Signature::NotChecked,
    }
}

fn has_no_signature(code: HRESULT) -> bool {
    [
        TRUST_E_NOSIGNATURE,
        TRUST_E_SUBJECT_FORM_UNKNOWN,
        TRUST_E_PROVIDER_UNKNOWN,
    ]
    .contains(&code)
}

/// An unknown issuer counts as bad, not as "couldn't check". Otherwise, swapping an app for one
/// with a homemade signature would go unnoticed.
fn is_bad(code: HRESULT) -> bool {
    [
        TRUST_E_BAD_DIGEST,
        TRUST_E_CERT_SIGNATURE,
        TRUST_E_EXPLICIT_DISTRUST,
        TRUST_E_SUBJECT_NOT_TRUSTED,
        CERT_E_CHAINING,
        CERT_E_EXPIRED,
        CERT_E_REVOKED,
        CERT_E_UNTRUSTEDCA,
        CERT_E_UNTRUSTEDROOT,
        CERT_E_WRONG_USAGE,
    ]
    .contains(&code)
}

fn in_file(path: &[u16], file: &File) -> Verified {
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        hFile: HANDLE(file.as_raw_handle()),
        ..Default::default()
    };
    verify(WINTRUST_DATA {
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        ..Default::default()
    })
}

fn in_catalog(path: &[u16], file: &File) -> Signature {
    let Some(catalogs) = Catalogs::open() else {
        return Signature::NotChecked;
    };
    let Some(mut hash) = catalogs.hash(file) else {
        return Signature::NotChecked;
    };
    let Some(catalog) = catalogs.find(&hash) else {
        return Signature::Unsigned;
    };
    // The catalog lists files by their hash, written in capital letters.
    let tag: String = hash.iter().map(|byte| format!("{byte:02X}")).collect();
    let tag = wide(Path::new(&tag));
    let mut info = WINTRUST_CATALOG_INFO {
        cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
        pcwszCatalogFilePath: PCWSTR(catalog.as_ptr()),
        pcwszMemberTag: PCWSTR(tag.as_ptr()),
        pcwszMemberFilePath: PCWSTR(path.as_ptr()),
        hMemberFile: HANDLE(file.as_raw_handle()),
        pbCalculatedFileHash: hash.as_mut_ptr(),
        cbCalculatedFileHash: hash.len() as u32,
        hCatAdmin: catalogs.0,
        ..Default::default()
    };
    to_signature(verify(WINTRUST_DATA {
        dwUnionChoice: WTD_CHOICE_CATALOG,
        Anonymous: WINTRUST_DATA_0 {
            pCatalog: &mut info,
        },
        ..Default::default()
    }))
}

/// Asks Windows, and returns the publisher when the signature is good.
///
/// Whatever `data` points to must stay alive during the call. Both callers keep it in a local
/// variable.
fn verify(data: WINTRUST_DATA) -> Verified {
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        // Asking whether a certificate was cancelled would mean going online.
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..data
    };
    // No window, so Windows can't show any messages.
    let nobody = HWND(-1_isize as *mut c_void);
    let mut ask = |data: &mut WINTRUST_DATA| {
        // SAFETY: `data` is filled in as Windows expects, and everything it points to is alive.
        HRESULT(unsafe { WinVerifyTrust(nobody, &mut action, from_mut(data).cast()) })
    };
    let answer = ask(&mut data);
    let result = if answer.is_ok() {
        Ok(publisher(data.hWVTStateData))
    } else {
        Err(answer)
    };
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    let _ = ask(&mut data);
    result
}

fn publisher(state: HANDLE) -> Option<String> {
    // SAFETY: the state comes from a successful check that isn't closed yet. Every pointer is
    // tested before it's used, and all of them stay valid until the state is closed.
    let certificate = unsafe {
        let data = WTHelperProvDataFromStateData(state);
        if data.is_null() {
            return None;
        }
        let signer = WTHelperGetProvSignerFromChain(data, 0, false, 0);
        if signer.is_null() {
            return None;
        }
        WTHelperGetProvCertFromChain(signer, 0).as_ref()?.pCert
    };
    if certificate.is_null() {
        return None;
    }
    // Large companies use several names for their products, but one name for the company.
    let company = szOID_ORGANIZATION_NAME.as_ptr().cast();
    name(certificate, CERT_NAME_ATTR_TYPE, Some(company))
        .or_else(|| name(certificate, CERT_NAME_SIMPLE_DISPLAY_TYPE, None))
}

fn name(
    certificate: *const CERT_CONTEXT,
    kind: u32,
    which: Option<*const c_void>,
) -> Option<String> {
    let mut buffer = [0_u16; 512];
    // SAFETY: the certificate is valid, `which` is a fixed text, and `buffer` is writable.
    let length = unsafe { CertGetNameStringW(certificate, kind, 0, which, Some(&mut buffer)) };
    // The length includes the zero at the end, so an empty name has length 1.
    let text = String::from_utf16_lossy(buffer.get(..(length as usize).checked_sub(1)?)?);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Windows' lists of signed files.
struct Catalogs(isize);

impl Catalogs {
    fn open() -> Option<Self> {
        let mut handle = 0;
        // SAFETY: `handle` is writable, and the name is a fixed text.
        unsafe { CryptCATAdminAcquireContext2(&mut handle, None, w!("SHA256"), None, None) }
            .ok()?;
        Some(Self(handle))
    }

    fn hash(&self, file: &File) -> Option<Vec<u8>> {
        let file = HANDLE(file.as_raw_handle());
        let mut hash = vec![0_u8; 32];
        let mut length = hash.len() as u32;
        // SAFETY: both handles are open, and `hash` is writable for `length` bytes.
        unsafe {
            CryptCATAdminCalcHashFromFileHandle2(
                self.0,
                file,
                &mut length,
                Some(hash.as_mut_ptr()),
                None,
            )
        }
        .ok()?;
        hash.truncate(length as usize);
        Some(hash)
    }

    /// The file name of the first catalog that lists this hash.
    fn find(&self, hash: &[u8]) -> Option<[u16; 260]> {
        // SAFETY: the handle is open.
        let found = unsafe { CryptCATAdminEnumCatalogFromHash(self.0, hash, None, None) };
        if found == 0 {
            return None;
        }
        let mut info = CATALOG_INFO {
            cbStruct: size_of::<CATALOG_INFO>() as u32,
            wszCatalogFile: [0; 260],
        };
        // SAFETY: `found` is valid until it's released, right after its only use.
        let result = unsafe {
            let result = CryptCATCatalogInfoFromContext(found, &mut info, 0);
            let _ = CryptCATAdminReleaseCatalogContext(self.0, found, 0);
            result
        };
        result.ok().map(|()| info.wszCatalogFile)
    }
}

impl Drop for Catalogs {
    fn drop(&mut self) {
        // SAFETY: the handle is open and never used again.
        let _ = unsafe { CryptCATAdminReleaseContext(self.0, 0) };
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: &str = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
    const WHOAMI: &str = r"C:\Windows\System32\whoami.exe";

    fn microsoft() -> Signature {
        Signature::Signed {
            publisher: "Microsoft Corporation".into(),
        }
    }

    #[test]
    fn reads_a_signature_inside_the_file() {
        assert_eq!(read(EDGE), microsoft());
    }

    #[test]
    fn reads_a_signature_from_a_catalog() {
        let path = wide(Path::new(WHOAMI));
        let inside = in_file(&path, &File::open(WHOAMI).unwrap());
        assert!(
            inside.is_err_and(has_no_signature),
            "a different example is needed"
        );
        assert_eq!(read(WHOAMI), microsoft());
    }

    #[test]
    fn a_copy_under_another_name_keeps_its_signature() {
        let folder = tempfile::tempdir().unwrap();
        for original in [EDGE, WHOAMI] {
            let copy = folder.path().join("copy.exe");
            std::fs::copy(original, &copy).unwrap();
            assert_eq!(read(copy.to_str().unwrap()), microsoft(), "{original}");
        }
    }

    #[test]
    fn notices_a_changed_file() {
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("changed.exe");
        let mut bytes = std::fs::read(EDGE).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        std::fs::write(&copy, bytes).unwrap();
        assert_eq!(read(copy.to_str().unwrap()), Signature::Invalid);
    }

    #[test]
    fn this_test_program_is_not_signed() {
        let own = std::env::current_exe().unwrap();
        assert_eq!(read(own.to_str().unwrap()), Signature::Unsigned);
    }

    #[test]
    fn a_missing_file_says_nothing() {
        assert_eq!(read(r"C:\Demo\missing.exe"), Signature::NotChecked);
        assert_eq!(stamp(r"C:\Demo\missing.exe"), None);
    }

    #[test]
    fn a_replaced_file_gets_another_stamp_even_with_the_old_date() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("demo.exe");
        let path = file.to_str().unwrap();
        std::fs::write(&file, "one").unwrap();
        let date = file.metadata().unwrap().modified().unwrap();
        let first = stamp(path).unwrap();
        assert_eq!(stamp(path).unwrap(), first);

        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(&file, "two").unwrap();
        let opened = File::options().write(true).open(&file).unwrap();
        opened.set_modified(date).unwrap();
        drop(opened);
        assert_ne!(stamp(path).unwrap(), first);
    }
}
