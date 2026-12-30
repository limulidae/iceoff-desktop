//! Windows draws each page of the PDF by itself, as fine as the printer is, and the picture goes to the printer.

use std::ffi::c_void;

use anyhow::{bail, ensure};
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, CreateDCW, DEVMODEW, DIB_RGB_COLORS, DM_COPIES, DM_DUPLEX, DM_ORIENTATION, DMDUP_SIMPLEX, DMDUP_VERTICAL, DMORIENT_LANDSCAPE,
    DMORIENT_PORTRAIT, DeleteDC, GetDeviceCaps, HALFTONE, HDC, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY,
    PHYSICALWIDTH, ResetDCW, SRCCOPY, SetStretchBltMode, StretchDIBits,
};
use windows::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE,
    PRINTER_INFO_4W,
};
use windows::Win32::Storage::Xps::{AbortDoc, DC_DUPLEX, DOCINFOW, DeviceCapabilitiesW, EndDoc, EndPage, StartDocW, StartPage};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};

use crate::{Job, Printer};

/// A picture in the form printers are given them, with nothing done to it.
const BMP: GUID = GUID::from_u128(0x69be_8bb4_d66d_47c8_865a_ed15_8943_3782);
/// Finer than this, nobody sees a difference, and a page takes many times the room.
const FINEST: u32 = 400;

pub fn printers() -> (Vec<Printer>, Option<String>) {
    let which = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut need, mut count) = (0, 0);
    // SAFETY: asked first how much room the answer takes, then given exactly that, in pieces large enough to hold pointers.
    let names: Vec<HSTRING> = unsafe {
        let _ = EnumPrintersW(which, None, 4, None, &raw mut need, &raw mut count);
        let mut room = vec![0_u64; (need as usize).div_ceil(8)];
        let bytes = std::slice::from_raw_parts_mut(room.as_mut_ptr().cast::<u8>(), room.len() * 8);
        if need == 0 || EnumPrintersW(which, None, 4, Some(bytes), &raw mut need, &raw mut count).is_err() {
            return (vec![], None);
        }
        let all = std::slice::from_raw_parts(room.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize);
        all.iter().filter_map(|p| p.pPrinterName.to_hstring().into()).collect()
    };
    let all = names
        .iter()
        .map(|n| {
            // SAFETY: both strings live until it returns, and this question is answered by the number alone.
            let sides = unsafe { DeviceCapabilitiesW(n, None, DC_DUPLEX, None, None) };
            Printer { both_sides: sides == 1, id: n.to_string(), name: n.to_string() }
        })
        .collect();
    let mut first = [0_u16; 512];
    let mut long = first.len() as u32;
    // SAFETY: it is told how much room there is.
    let is = unsafe { GetDefaultPrinterW(Some(PWSTR(first.as_mut_ptr())), &raw mut long) }.as_bool();
    (all, is.then(|| String::from_utf16_lossy(&first[..(long as usize).saturating_sub(1)])))
}

struct Open(PRINTER_HANDLE);

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it was opened, and is closed only here.
        let _ = unsafe { ClosePrinter(self.0) };
    }
}

struct Paper(HDC);

impl Drop for Paper {
    fn drop(&mut self) {
        // SAFETY: it was made by CreateDCW, and is given back only here.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// How the printer is set, with the copies and sides asked for.
fn set(name: &HSTRING, job: &Job) -> anyhow::Result<Vec<u64>> {
    const OUT: u32 = 2;
    const IN: u32 = 8;
    let mut printer = PRINTER_HANDLE::default();
    // SAFETY: the room for the settings is as large as the driver says it needs, and is aligned for them.
    unsafe {
        OpenPrinterW(name, &raw mut printer, None)?;
        let printer = Open(printer);
        let long = DocumentPropertiesW(None, printer.0, name, None, None, 0);
        ensure!(long as usize >= size_of::<DEVMODEW>() - 4 && long > 0, "the printer does not say how it is set");
        let mut room = vec![0_u64; (long as usize).div_ceil(8) + 1];
        let mode = room.as_mut_ptr().cast::<DEVMODEW>();
        ensure!(DocumentPropertiesW(None, printer.0, name, Some(mode), None, OUT) >= 0, "the printer does not say how it is set");
        (*mode).Anonymous1.Anonymous1.dmCopies = job.copies.max(1) as i16;
        (*mode).dmFields |= DM_COPIES;
        if (*mode).dmFields.contains(DM_DUPLEX) || job.both_sides {
            (*mode).dmDuplex = if job.both_sides { DMDUP_VERTICAL } else { DMDUP_SIMPLEX };
            (*mode).dmFields |= DM_DUPLEX;
        }
        // The driver has the last word on what goes together.
        ensure!(DocumentPropertiesW(None, printer.0, name, Some(mode), Some(mode), OUT | IN) >= 0, "the printer cannot be set that way");
        Ok(room)
    }
}

fn opened(pdf: &[u8]) -> anyhow::Result<PdfDocument> {
    let file = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&file)?;
    writer.WriteBytes(pdf)?;
    writer.StoreAsync()?.get()?;
    writer.DetachStream()?;
    file.Seek(0)?;
    Ok(PdfDocument::LoadFromStreamAsync(&file)?.get()?)
}

fn page(document: &PdfDocument, i: u32, dots: u32) -> anyhow::Result<Vec<u8>> {
    let page = document.GetPage(i)?;
    let size = page.Size()?;
    let options = PdfPageRenderOptions::new()?;
    // A page's size is told in 96ths of an inch.
    options.SetDestinationWidth((size.Width * dots as f32 / 96.).round() as u32)?;
    options.SetDestinationHeight((size.Height * dots as f32 / 96.).round() as u32)?;
    options.SetBitmapEncoderId(BMP)?;
    options.SetIsIgnoringHighContrast(true)?;
    let to = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&to, &options)?.get()?;
    let long = to.Size()? as u32;
    let from = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
    from.LoadAsync(long)?.get()?;
    let mut file = vec![0; long as usize];
    from.ReadBytes(&mut file)?;
    Ok(file)
}

pub fn print(pdf: &[u8], job: &Job) -> anyhow::Result<()> {
    out(pdf, job, None)
}

/// `to` is a file, for printers that make one and would ask where it goes.
fn out(pdf: &[u8], job: &Job, to: Option<&HSTRING>) -> anyhow::Result<()> {
    let document = opened(pdf)?;
    let name = HSTRING::from(&job.printer);
    let mut mode = set(&name, job)?;
    // SAFETY: the settings are those the driver has just written, and live as long as the paper.
    let paper = Paper(unsafe { CreateDCW(None, &name, None, Some(mode.as_ptr().cast())) });
    ensure!(!paper.0.is_invalid(), "the printer does not answer");
    // SAFETY: only asks for numbers.
    let is = |what| unsafe { GetDeviceCaps(Some(paper.0), what) };
    let title = HSTRING::from(&job.title);
    let about = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        lpszOutput: to.map_or(PCWSTR::null(), |t| PCWSTR(t.as_ptr())),
        ..DOCINFOW::default()
    };
    // SAFETY: both strings live until the document is ended.
    ensure!(unsafe { StartDocW(paper.0, &raw const about) } > 0, "the printer takes no document");
    // How the paper lies is what the printer is set to, until a page says otherwise.
    let mut lay = is(PHYSICALWIDTH) > is(PHYSICALHEIGHT);
    let all = (0..document.PageCount()?).try_for_each(|i| {
        let pages = document.GetPage(i)?.Size()?;
        // A page on its long side wants the paper turned. A printer that cannot is given the page as it is, and it is made to fit.
        let lies = pages.Width > pages.Height;
        if lies != lay {
            let mode = mode.as_mut_ptr().cast::<DEVMODEW>();
            // SAFETY: the settings are the driver's own, with only the side changed, and nothing is being printed between two pages.
            unsafe {
                (*mode).Anonymous1.Anonymous1.dmOrientation = if lies { DMORIENT_LANDSCAPE } else { DMORIENT_PORTRAIT } as i16;
                (*mode).dmFields |= DM_ORIENTATION;
                let _ = ResetDCW(paper.0, mode);
            }
            lay = lies;
        }
        let (across, down) = (is(LOGPIXELSX).max(1), is(LOGPIXELSY).max(1));
        let picture = page(&document, i, (across as u32).min(FINEST))?;
        // The whole of the page is laid on the whole of the paper, smaller if the paper is, and in its middle.
        let (wide, high) = (pages.Width / 96. * across as f32, pages.Height / 96. * down as f32);
        let (paper_wide, paper_high) = (is(PHYSICALWIDTH) as f32, is(PHYSICALHEIGHT) as f32);
        let share = (paper_wide / wide).min(paper_high / high).min(1.);
        let (w, h) = (wide * share, high * share);
        let x = ((paper_wide - w) / 2.) as i32 - is(PHYSICALOFFSETX);
        let y = ((paper_high - h) / 2.) as i32 - is(PHYSICALOFFSETY);
        let number = |at: usize| picture.get(at..at + 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        // A file's own header, then the picture's, then its points from where the first says.
        let (points, across, down) = (number(10) as usize, number(18), number(22));
        let bits = picture.get(28..30).map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])));
        let row = (across.max(0) as usize * bits).div_ceil(32) * 4;
        ensure!(
            picture.starts_with(b"BM") && bits >= 24 && picture.len() >= points + row * down.unsigned_abs() as usize,
            "a page could not be drawn"
        );
        // The header has to begin where a number may.
        let head: Vec<u32> = picture[14..points].chunks(4).map(|b| b.iter().rev().fold(0, |n, b| n << 8 | u32::from(*b))).collect();
        // SAFETY: the header says what the points are, and that there are enough of them was seen to above.
        unsafe {
            if StartPage(paper.0) <= 0 {
                bail!("the printer took no page");
            }
            SetStretchBltMode(paper.0, HALFTONE);
            let from = picture.as_ptr().add(points).cast::<c_void>();
            let info = head.as_ptr().cast::<BITMAPINFO>();
            let done = StretchDIBits(paper.0, x, y, w as i32, h as i32, 0, 0, across, down.abs(), Some(from), info, DIB_RGB_COLORS, SRCCOPY);
            ensure!(EndPage(paper.0) > 0 && done != 0, "the printer took no page");
        }
        Ok(())
    });
    // SAFETY: it was started above and is ended once.
    unsafe {
        if all.is_ok() {
            EndDoc(paper.0)
        } else {
            AbortDoc(paper.0)
        };
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows has a printer of its own that makes a PDF of what it is given. What it made is opened again and looked at.
    #[test]
    fn a_page_goes_out() {
        const PRINTER: &str = "Microsoft Print to PDF";
        let there = crate::printers();
        println!("{there:?}");
        if !there.iter().any(|p| p.id == PRINTER) {
            return;
        }
        let to = std::env::temp_dir().join(format!("iceoff-{}.pdf", std::process::id()));
        let _ = std::fs::remove_file(&to);
        let job = Job { both_sides: false, copies: 1, printer: PRINTER.into(), title: "iceoff".into() };
        out(include_bytes!("../page.pdf"), &job, Some(&HSTRING::from(to.as_path()))).unwrap();
        let made = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(200));
            std::fs::read(&to).ok().filter(|f| f.windows(5).any(|w| w == b"%%EOF"))
        });
        let made = made.expect("nothing came out");
        assert!(made.starts_with(b"%PDF-"));
        // The second page lies on its long side, and so does its paper.
        let sizes = [0, 1].map(|i| opened(&made).unwrap().GetPage(i).unwrap().Size().unwrap());
        println!("{sizes:?}");
        assert!(sizes[0].Width < sizes[0].Height && sizes[1].Width > sizes[1].Height);
        if let Ok(keep) = std::env::var("ICEOFF_PRINTED") {
            let keep = std::path::PathBuf::from(keep);
            std::fs::create_dir_all(keep.parent().unwrap()).unwrap();
            std::fs::write(keep, page(&opened(&made).unwrap(), 1, 72).unwrap()).unwrap();
        }
    }
}
