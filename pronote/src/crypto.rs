//! Primitives du protocole : AES-128-CBC PKCS#7, clés MD5, DEFLATE brut.
//! MD5 et l'absence d'authentification sont imposés par Pronote : la
//! confidentialité repose sur TLS, pas sur ce module.
use crate::Error;
use aes::Aes128;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use md5::{Digest, Md5};
use num_bigint::BigUint;
use sha2::Sha256;
use std::io::{Read, Write};
use zeroize::Zeroizing;

pub(crate) type Block = [u8; 16];

/// Taille maximale d'une réponse décompressée.
pub(crate) const MAX_INFLATED: u64 = 16 * 1024 * 1024;

/// Clé publique du serveur, reprise de pronotepy (MIT).
const MODULUS: &str = "130337874517286041778445012253514395801341480334668979416920989365464528904618150245388048105865059387076357492684573172203245221386376405947824377827224846860699130638566643129067735803555082190977267155957271492183684665050351182476506458843580431717209261903043895605014125081521285387341454154194253026277";
const MODULUS_BYTES: usize = 128;

pub(crate) fn md5(data: &[u8]) -> Block {
    Md5::digest(data).into()
}

pub(crate) fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| Error::Offline)?;
    Ok(bytes)
}

pub(crate) fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn unhex(text: &str) -> Result<Vec<u8>, Error> {
    let digit = |b: u8| char::from(b).to_digit(16).ok_or(Error::Format);
    if !text.len().is_multiple_of(2) {
        return Err(Error::Format);
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| Ok((digit(pair[0])? * 16 + digit(pair[1])?) as u8))
        .collect()
}

pub(crate) fn encrypt(data: &[u8], key: &Block, iv: &Block) -> Vec<u8> {
    cbc::Encryptor::<Aes128>::new(key.into(), iv.into()).encrypt_padded_vec::<Pkcs7>(data)
}

pub(crate) fn decrypt(data: &[u8], key: &Block, iv: &Block) -> Result<Zeroizing<Vec<u8>>, Error> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return Err(Error::Format);
    }
    cbc::Decryptor::<Aes128>::new(key.into(), iv.into())
        .decrypt_padded_vec::<Pkcs7>(data)
        .map(Zeroizing::new)
        .map_err(|_| Error::Format)
}

pub(crate) fn deflate(data: &[u8]) -> Result<Vec<u8>, Error> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    encoder.write_all(data).map_err(|_| Error::Format)?;
    encoder.finish().map_err(|_| Error::Format)
}

/// Refuse une réponse incomplète ou qui dépasse `limit` une fois décompressée.
pub(crate) fn inflate(data: &[u8], limit: u64) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    DeflateDecoder::new(data)
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::Format)?;
    if out.len() as u64 > limit {
        return Err(Error::Format);
    }
    Ok(out)
}

/// Clé qui répond au défi : elle dépend du mot de passe ou du jeton.
pub(crate) fn login_key(username: &str, salt: &str, password: &str) -> Zeroizing<Block> {
    let mut hash = Sha256::new();
    hash.update(salt);
    hash.update(password);
    let mut clear = Zeroizing::new(String::with_capacity(username.len() + 64));
    clear.push_str(username);
    clear.push_str(&hex(&hash.finalize()).to_uppercase());
    Zeroizing::new(md5(clear.as_bytes()))
}

/// Clé de session, donnée par le serveur sous forme d'octets en décimal : `0,1,2…`.
pub(crate) fn session_key(clear: &[u8]) -> Result<Zeroizing<Block>, Error> {
    let bytes: Option<Vec<u8>> = std::str::from_utf8(clear)
        .map_err(|_| Error::Format)?
        .split(',')
        .map(|n| n.trim().parse().ok())
        .collect();
    Ok(Zeroizing::new(md5(&Zeroizing::new(
        bytes.ok_or(Error::Format)?,
    ))))
}

/// RSA PKCS#1 v1.5, demandé par certaines pages pour le premier vecteur.
pub(crate) fn rsa(message: &Block) -> Result<Vec<u8>, Error> {
    // 00 02 <octets aléatoires non nuls> 00 <message>
    let mut block = vec![0, 2];
    while block.len() < MODULUS_BYTES - message.len() - 1 {
        block.extend(random::<1>()?.into_iter().filter(|b| *b != 0));
    }
    block.push(0);
    block.extend(message);
    let modulus: BigUint = MODULUS.parse().map_err(|_| Error::Format)?;
    let sealed = BigUint::from_bytes_be(&block)
        .modpow(&BigUint::from(65_537u32), &modulus)
        .to_bytes_be();
    let mut out = vec![0; MODULUS_BYTES - sealed.len()];
    out.extend(sealed);
    Ok(out)
}
