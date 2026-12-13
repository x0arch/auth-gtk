pub struct QrScanner;

impl QrScanner {
    pub fn decode_png_bytes(bytes: &[u8]) -> Result<String, String> {
        let img = image::load_from_memory(bytes)
            .map_err(|e| format!("Failed to load image: {}", e))?;

        let result = rxing::helpers::detect_in_image(img, Some(rxing::BarcodeFormat::QR_CODE))
            .map_err(|e| format!("QR code not detected: {}", e))?;

        Ok(result.getText().to_string())
    }
}
