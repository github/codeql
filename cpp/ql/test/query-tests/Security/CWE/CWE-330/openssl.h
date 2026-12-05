// OpenSSL declarations used by the randomness query tests.
struct EVP_CIPHER_CTX;
struct EVP_CIPHER;
struct EVP_PKEY;
struct ENGINE;
enum { EVP_PKEY_HMAC = 855 };

EVP_CIPHER_CTX *EVP_CIPHER_CTX_new();
const EVP_CIPHER *EVP_aes_128_cbc();
int EVP_EncryptInit_ex(EVP_CIPHER_CTX *, const EVP_CIPHER *, ENGINE *,
                       const unsigned char *key, const unsigned char *iv);
int EVP_EncryptUpdate(EVP_CIPHER_CTX *, unsigned char *, int *, const unsigned char *, int);
int EVP_EncryptFinal_ex(EVP_CIPHER_CTX *, unsigned char *, int *);
EVP_PKEY *EVP_PKEY_new_mac_key(int, ENGINE *, const unsigned char *, int);
int RAND_bytes(unsigned char *, int);
int RAND_priv_bytes(unsigned char *, int);
int RAND_pseudo_bytes(unsigned char *, int);
