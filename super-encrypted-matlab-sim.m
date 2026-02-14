// matlab
//
//% MATLAB Signal Simulation Script with AES and RSA Encryption
//% Description: This script simulates a secure RF transmission system
% using RSA for the key exchange and AES for data encryption, BPSK modulation, and noise addition.

%% Step 1: Set up simulation parameters
fs = 1e6; % Sampling frequency (1 MHz)
t = 0:1/fs:1-1/fs; % Time vector
carrier_freq = 100e3; % Carrier frequency (100 kHz)
data_rate = 1e3; % Data rate (1 kHz)
snr = 25; % Signal-to-noise ratio (25 dB)

%% Step 2: Generate random binary data and split into two parts
data_length = length(t);
data = randi([0 1], 1, data_length); % Random binary sequence
disp(['Original Data (First 20 Bits): ', num2str(data(1:20))]);
% Split data into session key and main data
session_key = data(1:128); % First 128 bits as session key
main_data = data(129:end); % Remaining bits

%% Step 3: Generate RSA Public and Private Keys (1024 bits)
key_size = 1024; % RSA key size (1024 bits)
rsa_key_pair = java.security.KeyPairGenerator.getInstance('RSA');
rsa_key_pair.initialize(key_size);
key_pair = rsa_key_pair.generateKeyPair();
% Extract RSA public and private keys
public_key = key_pair.getPublic();
private_key = key_pair.getPrivate();
% Convert session key to bytes and encrypt using RSA
session_key_bytes = uint8(session_key + '0'); % Convert binary to uint8 bytes
rsa_cipher = javax.crypto.Cipher.getInstance('RSA/ECB/PKCS1Padding');
rsa_cipher.init(javax.crypto.Cipher.ENCRYPT_MODE, public_key); % Initialize RSA cipher
encrypted_session_key = rsa_cipher.doFinal(session_key_bytes);
disp(['RSA Encrypted Session Key (Hex): ', dec2hex(encrypted_session_key)']);

%% Step 4: Use AES for main data encryption
% Convert binary data to hexadecimal string for AES input
main_data_hex = binaryVectorToHex(main_data(1:128)); % Take first 128 bits of main data
main_data_bytes = uint8(hex2dec(reshape(main_data_hex, 2, []).')); % Convert hex string to bytes
% Define AES-128 encryption key
aes_key = uint8(encrypted_session_key(1:16)); % Use first 16 bytes of RSA-encrypted key
aes_cipher = javax.crypto.Cipher.getInstance('AES/ECB/PKCS5Padding');
aes_key_spec = javax.crypto.spec.SecretKeySpec(aes_key, 'AES');
aes_cipher.init(javax.crypto.Cipher.ENCRYPT_MODE, aes_key_spec); % Initialize AES cipher
% Perform AES encryption on the main data
encrypted_main_data = aes_cipher.doFinal(main_data_bytes);
encrypted_main_data_bits = hexToBinaryVector(dec2hex(encrypted_main_data)); % Convert back to binary
disp(['AES Encrypted Main Data (First 20 Bits): ', num2str(encrypted_main_data_bits(1:20))]);

%% Step 5: BPSK Modulation
data_symbols = 2encrypted_main_data_bits - 1; % Convert binary to BPSK symbols (-1, 1)
carrier_wave = cos(2 * pi * carrier_freq * t(1:128)); % Carrier signal (128-bit)
modulated_signal = data_symbols . carrier_wave; % BPSK modulated signal

%% Step 6: Additive White Gaussian Noise (AWGN)
noisy_signal = awgn(modulated_signal, snr, 'measured'); % Noisy signal

%% Step 7: Demodulate the received signal
demodulated_signal = noisy_signal .* cos(2 * pi * carrier_freq * t(1:128)); % Coherent demodulation
demodulated_data = demodulated_signal > 0; % Convert back to binary data

%% Step 8: Decrypt RSA session key
rsa_cipher.init(javax.crypto.Cipher.DECRYPT_MODE, private_key); % Initialize RSA cipher for decryption
decrypted_session_key_bytes = rsa_cipher.doFinal(encrypted_session_key);
decrypted_session_key = decrypted_session_key_bytes - '0'; % Convert bytes back to binary
disp(['Decrypted RSA Session Key (First 20 Bits): ', num2str(decrypted_session_key(1:20))]);

%% Step 9: Decrypt AES Encrypted Main Data
% Use decrypted session key to decrypt main data
aes_cipher.init(javax.crypto.Cipher.DECRYPT_MODE, aes_key_spec); % Initialize AES cipher for decryption
decrypted_main_data_bytes = aes_cipher.doFinal(uint8(hexToBinaryVector(dec2hex(demodulated_data))));
decrypted_main_data_bits = hexToBinaryVector(dec2hex(decrypted_main_data_bytes));

disp(['Decrypted AES Main Data (First 20 Bits): ', num2str(decrypted_main_data_bits(1:20))]);
%% Step 10: Plot the signals for visualization
figure;

subplot(4, 1, 1);
plot(t(1:128), main_data(1:128), 'LineWidth', 1.5);
title('Original Main Data');
xlabel('Time (s)');
ylabel('Amplitude');
ylim([-0.5 1.5]);
subplot(4, 1, 2);

plot(t(1:128), encrypted_main_data_bits, 'LineWidth', 1.5);
title('AES Encrypted Main Data');
xlabel('Time (s)');
ylabel('Amplitude');
ylim([-0.5 1.5]);
subplot(4, 1, 3);

plot(t(1:128), noisy_signal, 'LineWidth', 1.5);
title('Noisy BPSK Signal (AWGN Channel)');
xlabel('Time (s)');
ylabel('Amplitude');
subplot(4, 1, 4);

plot(t(1:128), decrypted_main_data_bits, 'LineWidth', 1.5);
title('Decrypted Main Data');
xlabel('Time (s)');
ylabel('Amplitude');
ylim([-0.5 1.5]);


// i guess you sell linewidth/min?
// 
//  
// 
// 