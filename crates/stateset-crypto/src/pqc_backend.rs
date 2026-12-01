use ml_dsa::signature::{Keypair, Signer, Verifier};
use ml_dsa::{
    EncodedVerifyingKey as MlDsaEncodedVerifyingKey, MlDsa65, MlDsa87, Signature as MlDsaSignature,
    SigningKey as InnerMlDsaSigningKey, VerifyingKey as InnerMlDsaVerifyingKey,
};
use ml_kem::kem::{Decapsulate, KeyExport, TryKeyInit};
use ml_kem::{
    B32 as MlKemB32, DecapsulationKey768 as InnerMlKemDecapsulationKey768,
    DecapsulationKey1024 as InnerMlKemDecapsulationKey1024,
    EncapsulationKey768 as InnerMlKemEncapsulationKey768,
    EncapsulationKey1024 as InnerMlKemEncapsulationKey1024, Seed as MlKemSeed,
    ml_kem_768::Ciphertext as InnerMlKemCiphertext768,
    ml_kem_1024::Ciphertext as InnerMlKemCiphertext1024,
};
use slh_dsa::{
    Sha2_128s, Signature as InnerSlhSignature, SigningKey as InnerSlhSigningKey,
    VerifyingKey as InnerSlhVerifyingKey,
};

use crate::CryptoError;

pub(crate) struct MlDsa65SigningKey(InnerMlDsaSigningKey<MlDsa65>);

impl MlDsa65SigningKey {
    pub(crate) fn from_seed(seed: &[u8; 32]) -> Self {
        Self(InnerMlDsaSigningKey::<MlDsa65>::from_seed(&(*seed).into()))
    }

    pub(crate) fn verifying_key_bytes(&self) -> Vec<u8> {
        self.0.verifying_key().encode().as_slice().to_vec()
    }

    pub(crate) fn sign(&self, message: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        let signature: MlDsaSignature<MlDsa65> = self
            .0
            .try_sign(message)
            .map_err(|error| CryptoError::SignatureError(error.to_string()))?;
        Ok(signature.encode().as_slice().to_vec())
    }
}

pub(crate) struct MlDsa65VerifyingKey(InnerMlDsaVerifyingKey<MlDsa65>);

impl MlDsa65VerifyingKey {
    pub(crate) fn from_bytes(public_key: &[u8]) -> Result<Self, CryptoError> {
        let encoded = MlDsaEncodedVerifyingKey::<MlDsa65>::try_from(public_key)
            .map_err(|_| CryptoError::SignatureError("Invalid ML-DSA-65 public key".to_string()))?;
        Ok(Self(InnerMlDsaVerifyingKey::decode(&encoded)))
    }

    pub(crate) fn verify(&self, message: &[u8; 32], signature: &[u8]) -> Result<(), CryptoError> {
        let signature = MlDsaSignature::<MlDsa65>::try_from(signature)
            .map_err(|_| CryptoError::SignatureError("Invalid ML-DSA-65 signature".to_string()))?;
        self.0
            .verify(message, &signature)
            .map_err(|_| CryptoError::SignatureError("ML-DSA-65 verification failed".to_string()))
    }
}

pub(crate) struct MlKem768DecapsulationKey(InnerMlKemDecapsulationKey768);

impl MlKem768DecapsulationKey {
    pub(crate) fn from_seed(seed: &[u8; 64]) -> Self {
        Self(InnerMlKemDecapsulationKey768::from_seed(MlKemSeed::from(*seed)))
    }

    pub(crate) fn encapsulation_key_bytes(&self) -> Vec<u8> {
        self.0.encapsulation_key().to_bytes().as_slice().to_vec()
    }

    pub(crate) fn decapsulate(&self, ciphertext: &[u8]) -> Result<[u8; 32], CryptoError> {
        let ciphertext = InnerMlKemCiphertext768::try_from(ciphertext)
            .map_err(|_| CryptoError::KeyWrapError("Invalid ML-KEM-768 ciphertext".to_string()))?;
        let shared_secret = self.0.decapsulate(&ciphertext);
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(shared_secret.as_slice());
        Ok(bytes)
    }
}

pub(crate) struct MlKem768EncapsulationKey(InnerMlKemEncapsulationKey768);

impl MlKem768EncapsulationKey {
    pub(crate) fn from_bytes(public_key: &[u8]) -> Result<Self, CryptoError> {
        InnerMlKemEncapsulationKey768::new_from_slice(public_key)
            .map(Self)
            .map_err(|_| CryptoError::KeyWrapError("Invalid ML-KEM-768 public key".to_string()))
    }

    pub(crate) fn encapsulate_deterministic(&self, randomness: &[u8; 32]) -> (Vec<u8>, [u8; 32]) {
        let (ciphertext, shared_secret) =
            self.0.encapsulate_deterministic(&MlKemB32::from(*randomness));
        let mut shared_secret_bytes = [0u8; 32];
        shared_secret_bytes.copy_from_slice(shared_secret.as_slice());
        (ciphertext.as_slice().to_vec(), shared_secret_bytes)
    }
}

pub(crate) struct MlDsa87SigningKey(InnerMlDsaSigningKey<MlDsa87>);

impl MlDsa87SigningKey {
    pub(crate) fn from_seed(seed: &[u8; 32]) -> Self {
        Self(InnerMlDsaSigningKey::<MlDsa87>::from_seed(&(*seed).into()))
    }

    pub(crate) fn verifying_key_bytes(&self) -> Vec<u8> {
        self.0.verifying_key().encode().as_slice().to_vec()
    }

    pub(crate) fn sign(&self, message: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        let signature: MlDsaSignature<MlDsa87> = self
            .0
            .try_sign(message)
            .map_err(|error| CryptoError::SignatureError(error.to_string()))?;
        Ok(signature.encode().as_slice().to_vec())
    }
}

pub(crate) struct MlDsa87VerifyingKey(InnerMlDsaVerifyingKey<MlDsa87>);

impl MlDsa87VerifyingKey {
    pub(crate) fn from_bytes(public_key: &[u8]) -> Result<Self, CryptoError> {
        let encoded = MlDsaEncodedVerifyingKey::<MlDsa87>::try_from(public_key)
            .map_err(|_| CryptoError::SignatureError("Invalid ML-DSA-87 public key".to_string()))?;
        Ok(Self(InnerMlDsaVerifyingKey::decode(&encoded)))
    }

    pub(crate) fn verify(&self, message: &[u8; 32], signature: &[u8]) -> Result<(), CryptoError> {
        let signature = MlDsaSignature::<MlDsa87>::try_from(signature)
            .map_err(|_| CryptoError::SignatureError("Invalid ML-DSA-87 signature".to_string()))?;
        self.0
            .verify(message, &signature)
            .map_err(|_| CryptoError::SignatureError("ML-DSA-87 verification failed".to_string()))
    }
}

pub(crate) struct MlKem1024DecapsulationKey(InnerMlKemDecapsulationKey1024);

impl MlKem1024DecapsulationKey {
    pub(crate) fn from_seed(seed: &[u8; 64]) -> Self {
        Self(InnerMlKemDecapsulationKey1024::from_seed(MlKemSeed::from(*seed)))
    }

    pub(crate) fn encapsulation_key_bytes(&self) -> Vec<u8> {
        self.0.encapsulation_key().to_bytes().as_slice().to_vec()
    }

    pub(crate) fn decapsulate(&self, ciphertext: &[u8]) -> Result<[u8; 32], CryptoError> {
        let ciphertext = InnerMlKemCiphertext1024::try_from(ciphertext)
            .map_err(|_| CryptoError::KeyWrapError("Invalid ML-KEM-1024 ciphertext".to_string()))?;
        let shared_secret = self.0.decapsulate(&ciphertext);
        let mut bytes = [0u8; 32];
        bytes.copy_from_slice(shared_secret.as_slice());
        Ok(bytes)
    }
}

pub(crate) struct MlKem1024EncapsulationKey(InnerMlKemEncapsulationKey1024);

impl MlKem1024EncapsulationKey {
    pub(crate) fn from_bytes(public_key: &[u8]) -> Result<Self, CryptoError> {
        InnerMlKemEncapsulationKey1024::new_from_slice(public_key)
            .map(Self)
            .map_err(|_| CryptoError::KeyWrapError("Invalid ML-KEM-1024 public key".to_string()))
    }

    pub(crate) fn encapsulate_deterministic(&self, randomness: &[u8; 32]) -> (Vec<u8>, [u8; 32]) {
        let (ciphertext, shared_secret) =
            self.0.encapsulate_deterministic(&MlKemB32::from(*randomness));
        let mut shared_secret_bytes = [0u8; 32];
        shared_secret_bytes.copy_from_slice(shared_secret.as_slice());
        (ciphertext.as_slice().to_vec(), shared_secret_bytes)
    }
}

pub(crate) struct SlhDsaSha2_128sSigningKey(InnerSlhSigningKey<Sha2_128s>);

impl SlhDsaSha2_128sSigningKey {
    /// Construct a signing key deterministically from a 48-byte FIPS 205 seed
    /// (`sk_seed[16] || sk_prf[16] || pk_seed[16]`).
    pub(crate) fn from_seed(seed: &[u8; 48]) -> Self {
        Self(InnerSlhSigningKey::<Sha2_128s>::slh_keygen_internal(
            &seed[..16],
            &seed[16..32],
            &seed[32..48],
        ))
    }

    /// Reconstruct a signing key from its 64-byte FIPS 205 encoded form
    /// (`sk_seed[16] || sk_prf[16] || pk_seed[16] || pk_root[16]`).
    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        let sk = InnerSlhSigningKey::<Sha2_128s>::try_from(bytes).map_err(|_| {
            CryptoError::SignatureError("Invalid SLH-DSA-SHA2-128s signing key".to_string())
        })?;
        Ok(Self(sk))
    }

    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        self.0.to_vec()
    }

    pub(crate) fn verifying_key_bytes(&self) -> Vec<u8> {
        self.0.as_ref().to_vec()
    }

    pub(crate) fn sign(&self, message: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        let signature: InnerSlhSignature<Sha2_128s> = self
            .0
            .try_sign(message.as_slice())
            .map_err(|error| CryptoError::SignatureError(error.to_string()))?;
        Ok(signature.to_vec())
    }
}

pub(crate) struct SlhDsaSha2_128sVerifyingKey(InnerSlhVerifyingKey<Sha2_128s>);

impl SlhDsaSha2_128sVerifyingKey {
    pub(crate) fn from_bytes(public_key: &[u8]) -> Result<Self, CryptoError> {
        let vk = InnerSlhVerifyingKey::<Sha2_128s>::try_from(public_key).map_err(|_| {
            CryptoError::SignatureError("Invalid SLH-DSA-SHA2-128s public key".to_string())
        })?;
        Ok(Self(vk))
    }

    pub(crate) fn verify(&self, message: &[u8; 32], signature: &[u8]) -> Result<(), CryptoError> {
        let signature = InnerSlhSignature::<Sha2_128s>::try_from(signature).map_err(|_| {
            CryptoError::SignatureError("Invalid SLH-DSA-SHA2-128s signature".to_string())
        })?;
        self.0.verify(message.as_slice(), &signature).map_err(|_| {
            CryptoError::SignatureError("SLH-DSA-SHA2-128s verification failed".to_string())
        })
    }
}
