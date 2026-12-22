//! Reads who signed a program, using only what is already on this computer.
//!
//! A signature is either inside the file, or in one of Windows' own lists, called catalogs.
//! Windows signs most of its own programs in the second way.

use std::ffi::c_void;
use std::fs::File;
use std::io::Seek;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::from_mut;

use mukhbir_core::Signature;
use windows::Win32::Foundation::{
    CRYPT_E_FILE_ERROR, ERROR_NOT_FOUND, GetLastError, HANDLE, HWND, S_OK, TRUST_E_NOSIGNATURE,
    TRUST_E_PROVIDER_UNKNOWN, TRUST_E_SUBJECT_FORM_UNKNOWN, TRUST_E_SYSTEM_ERROR,
};
use windows::Win32::Security::Cryptography::Catalog::{
    CATALOG_INFO, CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2,
    CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseContext, CryptCATCatalogInfoFromContext,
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
use windows::core::{HRESULT, PCWSTR, w};

/// Checks the whole file each time. Its size and dates prove nothing, because any program can
/// set them back after changing it.
pub fn read(path: &str) -> Signature {
    let Some(path) = exact(path) else {
        return Signature::NotChecked;
    };
    let Ok(file) = File::open(&path) else {
        return Signature::NotChecked;
    };
    let path = wide(Path::new(&path));
    match in_file(&path, &file) {
        Err(code) if has_no_signature(code) => in_catalog(&path, &file),
        result => to_signature(result),
    }
}

/// Normally, Windows ignores a dot or space at the end of a name. A program called `demo.exe.`
/// could then borrow the signature of the `demo.exe` beside it. This prefix turns that off.
fn exact(path: &str) -> Option<String> {
    // The name has a part that can't be written as text, so we don't know which file it is.
    if path.contains('\u{FFFD}') {
        return None;
    }
    Some(match path.strip_prefix(r"\\") {
        Some(rest) if rest.starts_with(r"?\") => path.to_string(),
        Some(share) => format!(r"\\?\UNC\{share}"),
        None => format!(r"\\?\{path}"),
    })
}

type Verified = Result<Option<String>, HRESULT>;

fn to_signature(result: Verified) -> Signature {
    match result {
        Ok(Some(publisher)) => Signature::Signed { publisher },
        // Signed by nobody in particular is no better than not trusted.
        Ok(None) => Signature::Invalid,
        Err(code) if has_no_signature(code) => Signature::Unsigned,
        Err(code) if is_system_error(code) => Signature::NotChecked,
        Err(_) => Signature::Invalid,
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

/// The computer had a problem, so this says nothing about the file.
///
/// Every other error means that Windows rejects the signature, also when nobody knows who issued
/// it. Otherwise, swapping an app for one with a homemade or broken signature would go unnoticed.
fn is_system_error(code: HRESULT) -> bool {
    const FACILITY_WIN32: i32 = 7;
    let facility = (code.0 >> 16) & 0x1FFF;
    facility == FACILITY_WIN32 || [TRUST_E_SYSTEM_ERROR, CRYPT_E_FILE_ERROR].contains(&code)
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
        // Windows gives up on a program with a damaged signature table, although it still runs.
        return if can_be_read(file) {
            Signature::Unsigned
        } else {
            Signature::NotChecked
        };
    };
    let lists = catalogs.find(&hash);
    combine(lists.into_iter().map(|list| match list {
        Some(list) => in_list(&catalogs, &list, &mut hash, path, file),
        None => Signature::NotChecked,
    }))
}

fn can_be_read(mut file: &File) -> bool {
    file.rewind().is_ok() && std::io::copy(&mut file, &mut std::io::sink()).is_ok()
}

/// Several catalogs can list the same file, and one good one is enough. If we couldn't look at
/// all of them, a good one may be missing, so we don't call the file bad.
fn combine(answers: impl Iterator<Item = Signature>) -> Signature {
    let mut result = Signature::Unsigned;
    for answer in answers {
        match answer {
            Signature::Signed { .. } => return answer,
            Signature::NotChecked => result = answer,
            _ if result != Signature::NotChecked => result = answer,
            _ => {}
        }
    }
    result
}

fn in_list(
    catalogs: &Catalogs,
    list: &[u16; 260],
    hash: &mut [u8],
    path: &[u16],
    file: &File,
) -> Signature {
    // The catalog lists files by their hash, written in capital letters.
    let tag: String = hash.iter().map(|byte| format!("{byte:02X}")).collect();
    let tag = wide(Path::new(&tag));
    let mut info = WINTRUST_CATALOG_INFO {
        cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
        pcwszCatalogFilePath: PCWSTR(list.as_ptr()),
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
    let result = if answer == S_OK {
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

    /// The file names of all catalogs that list this hash, with `None` wherever Windows
    /// couldn't answer.
    fn find(&self, hash: &[u8]) -> Vec<Option<[u16; 260]>> {
        let mut lists = Vec::new();
        let mut found = 0;
        loop {
            // SAFETY: the handle is open. `found` is 0 or the entry before, which this releases.
            let (next, error) = unsafe {
                let next = CryptCATAdminEnumCatalogFromHash(self.0, hash, None, Some(&mut found));
                (next, GetLastError())
            };
            if next == 0 {
                if error != ERROR_NOT_FOUND {
                    lists.push(None);
                }
                return lists;
            }
            found = next;
            let mut info = CATALOG_INFO {
                cbStruct: size_of::<CATALOG_INFO>() as u32,
                wszCatalogFile: [0; 260],
            };
            // SAFETY: `found` is valid until the next search, and `info` is writable.
            let result = unsafe { CryptCATCatalogInfoFromContext(found, &mut info, 0) };
            lists.push(result.is_ok().then_some(info.wszCatalogFile));
        }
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
    }

    /// Such a name is only possible with the prefix, and Windows Explorer can't show it properly.
    #[test]
    fn a_dot_or_space_at_the_end_does_not_borrow_a_signature() {
        let folder = tempfile::tempdir().unwrap();
        let good = folder.path().join("demo.exe");
        std::fs::copy(WHOAMI, &good).unwrap();
        let own = std::env::current_exe().unwrap();
        for end in [".", " "] {
            let bad = format!("{}{end}", good.display());
            let prefixed = format!(r"\\?\{bad}");
            std::fs::copy(&own, &prefixed).unwrap();
            let answer = read(&bad);
            std::fs::remove_file(&prefixed).unwrap();
            assert_eq!(answer, Signature::Unsigned);
        }
        assert_eq!(read(good.to_str().unwrap()), microsoft());
    }

    #[test]
    fn one_good_catalog_is_enough_and_a_missing_one_leaves_it_open() {
        use Signature::{Invalid, NotChecked, Unsigned};
        let combine = |answers: &[Signature]| combine(answers.iter().cloned());
        assert_eq!(combine(&[]), Unsigned);
        assert_eq!(combine(&[Invalid]), Invalid);
        assert_eq!(combine(&[Invalid, microsoft()]), microsoft());
        assert_eq!(combine(&[NotChecked, microsoft()]), microsoft());
        assert_eq!(combine(&[NotChecked, Invalid]), NotChecked);
        assert_eq!(combine(&[Invalid, NotChecked]), NotChecked);
    }

    /// Such a file still runs, so "couldn't check" would hide a swapped app.
    #[test]
    fn a_damaged_signature_table_is_not_an_excuse() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("demo.exe");
        let original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let start = u32::from_le_bytes(original[0x3C..0x40].try_into().unwrap()) as usize;
        // In a 64-bit program, the place and size of the signatures are 168 bytes after "PE".
        let table = start + 24 + 112 + 4 * 8;
        let end = original.len() as u32;
        for (place, size) in [
            (end + 4096, 4096),
            (end - 8, 4096),
            (u32::MAX - 7, 8),
            (8, u32::MAX),
        ] {
            let mut bytes = original.clone();
            bytes[table..table + 4].copy_from_slice(&place.to_le_bytes());
            bytes[table + 4..table + 8].copy_from_slice(&size.to_le_bytes());
            std::fs::write(&file, bytes).unwrap();
            let answer = read(file.to_str().unwrap());
            assert!(
                [Signature::Unsigned, Signature::Invalid].contains(&answer),
                "{place} {size} {answer:?}"
            );
        }
    }

    #[test]
    fn a_name_that_is_not_text_is_not_checked() {
        assert_eq!(exact("C:\\Demo\\\u{FFFD}.exe"), None);
    }

    #[test]
    fn keeps_network_folders_and_prefixed_paths() {
        let is = |path: &str, wanted: &str| assert_eq!(exact(path).as_deref(), Some(wanted));
        is(r"C:\Demo\demo.exe", r"\\?\C:\Demo\demo.exe");
        is(r"\\server\demo.exe", r"\\?\UNC\server\demo.exe");
        is(r"\\?\C:\Demo\demo.exe", r"\\?\C:\Demo\demo.exe");
    }

    #[test]
    fn a_rejected_signature_is_bad_but_a_computer_problem_is_not() {
        use windows::Win32::Foundation::{
            CERT_E_CHAINING, CERT_E_EXPIRED, CERT_E_MALFORMED, CERT_E_PURPOSE, CERT_E_REVOKED,
            CERT_E_UNTRUSTEDCA, CERT_E_UNTRUSTEDROOT, CERT_E_UNTRUSTEDTESTROOT, CERT_E_WRONG_USAGE,
            ERROR_SHARING_VIOLATION, TRUST_E_BAD_DIGEST, TRUST_E_CERT_SIGNATURE,
            TRUST_E_COUNTER_SIGNER, TRUST_E_EXPLICIT_DISTRUST, TRUST_E_MALFORMED_SIGNATURE,
            TRUST_E_NO_SIGNER_CERT, TRUST_E_SUBJECT_NOT_TRUSTED, TRUST_E_TIME_STAMP,
        };
        for code in [
            CERT_E_CHAINING,
            CERT_E_EXPIRED,
            CERT_E_MALFORMED,
            CERT_E_PURPOSE,
            CERT_E_REVOKED,
            CERT_E_UNTRUSTEDCA,
            CERT_E_UNTRUSTEDROOT,
            CERT_E_UNTRUSTEDTESTROOT,
            CERT_E_WRONG_USAGE,
            TRUST_E_BAD_DIGEST,
            TRUST_E_CERT_SIGNATURE,
            TRUST_E_COUNTER_SIGNER,
            TRUST_E_EXPLICIT_DISTRUST,
            TRUST_E_MALFORMED_SIGNATURE,
            TRUST_E_NO_SIGNER_CERT,
            TRUST_E_SUBJECT_NOT_TRUSTED,
            TRUST_E_TIME_STAMP,
        ] {
            assert_eq!(to_signature(Err(code)), Signature::Invalid, "{code:?}");
        }
        for code in [
            ERROR_SHARING_VIOLATION.to_hresult(),
            TRUST_E_SYSTEM_ERROR,
            CRYPT_E_FILE_ERROR,
        ] {
            assert_eq!(to_signature(Err(code)), Signature::NotChecked, "{code:?}");
        }
    }
}
