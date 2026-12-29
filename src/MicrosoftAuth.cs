using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

namespace PplLauncher
{
    public class AuthAccount
    {
        public string Username = "";
        public string Uuid = "";
        public string AccessToken = "";
        public string RefreshToken = "";
        public bool HasJavaLicense;
        public long ExpiresUnix;
    }

    public class DeviceCodeInfo
    {
        public string UserCode = "";
        public string DeviceCode = "";
        public string VerificationUri = "";
        public int IntervalSec = 5;
        public int ExpiresInSec = 900;
    }

    public static class MicrosoftAuth
    {
        private static readonly HttpClient Http = new HttpClient();
        private static readonly DateTime UnixEpoch = new DateTime(1970, 1, 1, 0, 0, 0, DateTimeKind.Utc);

        private static string AuthFile { get { return Path.Combine(LauncherConfig.DataDir, "auth.dat"); } }

        static MicrosoftAuth()
        {
            NetCompat.ConfigureNetwork();
            Http.Timeout = TimeSpan.FromSeconds(25);
            Http.DefaultRequestHeaders.Accept.Clear();
            Http.DefaultRequestHeaders.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        }

        private static long GetUnixNow()
        {
            return (long)(DateTime.UtcNow - UnixEpoch).TotalSeconds;
        }

        private static string ResolveClientId(string clientId)
        {
            if (string.IsNullOrWhiteSpace(clientId) || clientId.Trim() == "00000000402b5328")
            {
                return LauncherConfig.DefaultMicrosoftClientId;
            }
            return clientId.Trim();
        }

        public static bool IsExpired(AuthAccount acc)
        {
            if (acc == null || string.IsNullOrEmpty(acc.AccessToken) || acc.ExpiresUnix <= 0)
            {
                return true;
            }
            return GetUnixNow() >= acc.ExpiresUnix;
        }

        public static AuthAccount LoadSaved()
        {
            try
            {
                if (!File.Exists(AuthFile)) return null;
                byte[] enc = File.ReadAllBytes(AuthFile);
                byte[] dec = ProtectedData.Unprotect(enc, null, DataProtectionScope.CurrentUser);
                string json = Encoding.UTF8.GetString(dec);
                return JsonUtil.Deserialize<AuthAccount>(json);
            }
            catch
            {
                return null;
            }
        }

        public static void Save(AuthAccount acc)
        {
            if (acc == null) return;
            string tmp = null;
            try
            {
                string target = AuthFile;
                string dir = Path.GetDirectoryName(target);
                if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                {
                    Directory.CreateDirectory(dir);
                }

                string json = JsonUtil.Serialize(acc);
                byte[] raw = Encoding.UTF8.GetBytes(json);
                byte[] enc = ProtectedData.Protect(raw, null, DataProtectionScope.CurrentUser);

                tmp = target + ".tmp." + Guid.NewGuid().ToString("N");
                File.WriteAllBytes(tmp, enc);

                if (File.Exists(target))
                {
                    try
                    {
                        File.Replace(tmp, target, null, true);
                        tmp = null;
                    }
                    catch
                    {
                        File.Copy(tmp, target, true);
                    }
                }
                else
                {
                    File.Move(tmp, target);
                    tmp = null;
                }
            }
            catch { }
            finally
            {
                if (!string.IsNullOrEmpty(tmp) && File.Exists(tmp))
                {
                    try { File.Delete(tmp); } catch { }
                }
            }
        }

        public static void SignOut()
        {
            try
            {
                if (File.Exists(AuthFile)) File.Delete(AuthFile);
            }
            catch { }
            GameLauncher.DeleteLaunchArgsFile();
        }

        public static async Task<DeviceCodeInfo> RequestDeviceCodeAsync(string clientId)
        {
            string resolvedClientId = ResolveClientId(clientId);
            try
            {
                Dictionary<string, string> form = new Dictionary<string, string>();
                form["client_id"] = resolvedClientId;
                form["scope"] = "XboxLive.signin offline_access";

                using (HttpRequestMessage req = new HttpRequestMessage(HttpMethod.Post, "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode"))
                {
                    req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
                    req.Content = new FormUrlEncodedContent(form);
                    using (HttpResponseMessage resp = await Http.SendAsync(req))
                    {
                        string body = await resp.Content.ReadAsStringAsync();
                        IDictionary<string, object> o = JsonUtil.ParseDict(body);
                        string deviceCode = JsonUtil.GetStr(o, "device_code", "");
                        if (!resp.IsSuccessStatusCode || o == null || string.IsNullOrEmpty(deviceCode))
                        {
                            string errDesc = JsonUtil.GetStr(o, "error_description", "");
                            string errCode = JsonUtil.GetStr(o, "error", "");
                            string detail = !string.IsNullOrEmpty(errDesc) ? errDesc : (!string.IsNullOrEmpty(errCode) ? errCode : Truncate(body, 220));
                            throw new Exception(Lang.T("Ошибка Microsoft OAuth: ", "Microsoft OAuth error: ") + detail);
                        }

                        DeviceCodeInfo info = new DeviceCodeInfo();
                        info.DeviceCode = deviceCode;
                        info.UserCode = JsonUtil.GetStr(o, "user_code", "");
                        info.VerificationUri = JsonUtil.GetStr(o, "verification_uri", "https://www.microsoft.com/link");
                        if (string.IsNullOrEmpty(info.VerificationUri))
                        {
                            info.VerificationUri = "https://www.microsoft.com/link";
                        }
                        info.IntervalSec = JsonUtil.GetInt(o, "interval", 5);
                        if (info.IntervalSec < 2) info.IntervalSec = 5;
                        info.ExpiresInSec = JsonUtil.GetInt(o, "expires_in", 900);
                        if (info.ExpiresInSec <= 0) info.ExpiresInSec = 900;
                        return info;
                    }
                }
            }
            catch (Exception ex)
            {
                if (ex.Message != null && (ex.Message.StartsWith("Ошибка Microsoft OAuth:") || ex.Message.StartsWith("Microsoft OAuth error:")))
                {
                    throw;
                }
                string msg = ex.Message;
                if (ex.InnerException != null) msg += " (" + ex.InnerException.Message + ")";
                throw new Exception(Lang.T("Не удалось связаться с Microsoft: ", "Failed to reach Microsoft: ") + msg);
            }
        }

        public static Task<AuthAccount> PollDeviceCodeAsync(string clientId, DeviceCodeInfo dc)
        {
            return PollDeviceCodeAsync(clientId, dc, CancellationToken.None);
        }

        public static async Task<AuthAccount> PollDeviceCodeAsync(string clientId, DeviceCodeInfo dc, CancellationToken ct)
        {
            if (dc == null || string.IsNullOrEmpty(dc.DeviceCode))
            {
                throw new Exception(Lang.T("Неверный код устройства Microsoft.", "Invalid Microsoft device code."));
            }

            string resolvedClientId = ResolveClientId(clientId);
            int intervalSec = Math.Max(2, dc.IntervalSec > 0 ? dc.IntervalSec : 5);
            int maxWaitSec = (dc.ExpiresInSec > 0) ? Math.Min(dc.ExpiresInSec, 900) : 300;
            DateTime deadline = DateTime.UtcNow.AddSeconds(maxWaitSec);
            int consecutiveTransientErrors = 0;

            while (DateTime.UtcNow < deadline)
            {
                ct.ThrowIfCancellationRequested();
                await Task.Delay(intervalSec * 1000, ct);
                ct.ThrowIfCancellationRequested();

                Dictionary<string, string> form = new Dictionary<string, string>();
                form["grant_type"] = "urn:ietf:params:oauth:grant-type:device_code";
                form["client_id"] = resolvedClientId;
                form["device_code"] = dc.DeviceCode;

                int statusCode = 0;
                bool isSuccess = false;
                string body = "";

                try
                {
                    using (HttpRequestMessage req = new HttpRequestMessage(HttpMethod.Post, "https://login.microsoftonline.com/consumers/oauth2/v2.0/token"))
                    {
                        req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
                        req.Content = new FormUrlEncodedContent(form);
                        using (HttpResponseMessage resp = await Http.SendAsync(req, ct))
                        {
                            statusCode = (int)resp.StatusCode;
                            isSuccess = resp.IsSuccessStatusCode;
                            body = await resp.Content.ReadAsStringAsync();
                        }
                    }
                }
                catch (OperationCanceledException)
                {
                    if (ct.IsCancellationRequested) throw;
                    consecutiveTransientErrors++;
                    if (consecutiveTransientErrors > 3)
                    {
                        throw new Exception(Lang.T("Потеряна связь с сервером Microsoft (таймаут). Попробуйте снова.", "Lost connection to Microsoft server (timeout). Please try again."));
                    }
                    continue;
                }
                catch (HttpRequestException ex)
                {
                    consecutiveTransientErrors++;
                    if (consecutiveTransientErrors > 3)
                    {
                        throw new Exception(Lang.T("Сетевая ошибка при входе в Microsoft: ", "Network error during Microsoft sign-in: ") + ex.Message);
                    }
                    continue;
                }

                if (statusCode >= 500)
                {
                    consecutiveTransientErrors++;
                    if (consecutiveTransientErrors > 3)
                    {
                        throw new Exception(Lang.T("Сервер Microsoft временно недоступен (HTTP ", "Microsoft server is temporarily unavailable (HTTP ") + statusCode + ").");
                    }
                    continue;
                }

                consecutiveTransientErrors = 0;
                IDictionary<string, object> o = JsonUtil.ParseDict(body);
                string accessToken = JsonUtil.GetStr(o, "access_token", "");

                if (isSuccess && !string.IsNullOrEmpty(accessToken))
                {
                    string refresh = JsonUtil.GetStr(o, "refresh_token", "");
                    AuthAccount acc = await ExchangeForMinecraftAsync(accessToken, refresh, ct);
                    Save(acc);
                    return acc;
                }

                string err = JsonUtil.GetStr(o, "error", "");
                if (err == "authorization_pending")
                {
                    continue;
                }
                if (err == "slow_down")
                {
                    intervalSec += 5;
                    continue;
                }
                if (err == "authorization_declined")
                {
                    throw new Exception(Lang.T("Вы отклонили вход в аккаунт Microsoft.", "You declined the Microsoft sign-in."));
                }
                if (err == "expired_token")
                {
                    throw new Exception(Lang.T("Срок действия кода истёк. Нажмите «Войти» и попробуйте снова.", "The sign-in code expired. Click 'Sign in' to try again."));
                }
                if (err == "access_denied")
                {
                    throw new Exception(Lang.T("Доступ запрещён при авторизации Microsoft.", "Access was denied during Microsoft authorization."));
                }

                string errDesc = JsonUtil.GetStr(o, "error_description", "");
                string detail = !string.IsNullOrEmpty(errDesc) ? errDesc : (!string.IsNullOrEmpty(err) ? err : ("HTTP " + statusCode));
                throw new Exception(Lang.T("Ошибка входа Microsoft: ", "Microsoft sign-in error: ") + detail);
            }

            throw new Exception(Lang.T("Время входа истекло. Попробуйте снова.", "Sign-in timed out. Please try again."));
        }

        public static async Task<AuthAccount> RefreshAsync(string clientId, AuthAccount acc)
        {
            if (acc == null || string.IsNullOrEmpty(acc.RefreshToken))
            {
                throw new Exception(Lang.T("Сессия истекла. Войдите через Microsoft заново.", "Session expired. Please sign in with Microsoft again."));
            }

            string resolvedClientId = ResolveClientId(clientId);
            Dictionary<string, string> form = new Dictionary<string, string>();
            form["client_id"] = resolvedClientId;
            form["grant_type"] = "refresh_token";
            form["refresh_token"] = acc.RefreshToken;
            form["scope"] = "XboxLive.signin offline_access";

            using (HttpRequestMessage req = new HttpRequestMessage(HttpMethod.Post, "https://login.microsoftonline.com/consumers/oauth2/v2.0/token"))
            {
                req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
                req.Content = new FormUrlEncodedContent(form);
                using (HttpResponseMessage resp = await Http.SendAsync(req))
                {
                    string body = await resp.Content.ReadAsStringAsync();
                    IDictionary<string, object> o = JsonUtil.ParseDict(body);
                    string msToken = JsonUtil.GetStr(o, "access_token", "");
                    if (!resp.IsSuccessStatusCode || string.IsNullOrEmpty(msToken))
                    {
                        string err = JsonUtil.GetStr(o, "error", "");
                        string desc = JsonUtil.GetStr(o, "error_description", "");
                        string detail = !string.IsNullOrEmpty(err) ? err : ("HTTP " + (int)resp.StatusCode);
                        if (!string.IsNullOrEmpty(desc)) detail = detail + " — " + Truncate(desc, 140);
                        throw new Exception(Lang.T("Не удалось обновить сессию Microsoft (войдите заново): ", "Failed to refresh Microsoft session (please sign in again): ") + detail);
                    }

                    string newRefresh = JsonUtil.GetStr(o, "refresh_token", "");
                    if (string.IsNullOrEmpty(newRefresh)) newRefresh = acc.RefreshToken;

                    AuthAccount refreshed = await ExchangeForMinecraftAsync(msToken, newRefresh, CancellationToken.None);
                    Save(refreshed);
                    return refreshed;
                }
            }
        }

        internal static string ParseXblUhsFromJson(string json)
        {
            IDictionary<string, object> xblResp = JsonUtil.ParseDict(json);
            return ParseXblUhsFromDict(xblResp);
        }

        private static string ParseXblUhsFromDict(IDictionary<string, object> xblResp)
        {
            if (xblResp == null || !xblResp.ContainsKey("DisplayClaims")) return "";
            IDictionary<string, object> disp = JsonUtil.AsDict(xblResp["DisplayClaims"]);
            if (disp == null || !disp.ContainsKey("xui")) return "";
            IList xui = JsonUtil.AsList(disp["xui"]);
            if (xui == null || xui.Count == 0) return "";
            IDictionary<string, object> first = JsonUtil.AsDict(xui[0]);
            if (first == null) return "";
            return JsonUtil.GetStr(first, "uhs", "");
        }

        internal static string FormatXstsError(string responseBody)
        {
            IDictionary<string, object> errObj = JsonUtil.ParseDict(responseBody);
            long xerr = JsonUtil.GetLong(errObj, "XErr", 0);
            if (xerr == 2148916233L)
            {
                return Lang.T(
                    "У этого аккаунта Microsoft нет профиля Xbox. Создайте профиль на xbox.com и повторите вход.",
                    "This Microsoft account has no Xbox profile. Create one at xbox.com and sign in again."
                );
            }
            if (xerr == 2148916235L)
            {
                return Lang.T(
                    "Xbox Live недоступен в вашей стране или регионе.",
                    "Xbox Live is not available in your country or region."
                );
            }
            if (xerr == 2148916236L || xerr == 2148916237L)
            {
                return Lang.T(
                    "Требуется подтверждение возраста в аккаунте Xbox Live (проверьте настройки Microsoft).",
                    "Adult age verification is required on this Xbox Live account."
                );
            }
            if (xerr == 2148916238L)
            {
                return Lang.T(
                    "Это детский аккаунт Microsoft. Взрослый должен добавить его в семейную группу Microsoft (account.microsoft.com/family).",
                    "This is a child Microsoft account. An adult must add it to a Microsoft Family group."
                );
            }

            string msg = JsonUtil.GetStr(errObj, "Message", "");
            if (xerr != 0)
            {
                return Lang.T("Ошибка Xbox Live XSTS (код ", "Xbox Live XSTS error (code ") + xerr + ")" + (string.IsNullOrEmpty(msg) ? "" : (": " + msg));
            }
            return Lang.T("Ошибка авторизации Xbox Live XSTS: ", "Xbox Live XSTS authorization error: ") + Truncate(responseBody, 200);
        }

        private static async Task<AuthAccount> ExchangeForMinecraftAsync(string msAccessToken, string refreshToken, CancellationToken ct)
        {
            // 1. Xbox Live User Authenticate
            Dictionary<string, object> xblProps = new Dictionary<string, object>();
            xblProps["AuthMethod"] = "RPS";
            xblProps["SiteName"] = "user.auth.xboxlive.com";
            xblProps["RpsTicket"] = "d=" + msAccessToken;

            Dictionary<string, object> xblReq = new Dictionary<string, object>();
            xblReq["Properties"] = xblProps;
            xblReq["RelyingParty"] = "http://auth.xboxlive.com";
            xblReq["TokenType"] = "JWT";

            RawHttpResult xblRaw = await PostJsonRawAsync("https://user.auth.xboxlive.com/user/authenticate", xblReq, ct);
            if (!xblRaw.IsSuccess)
            {
                throw new Exception(Lang.T("Ошибка входа Xbox Live (HTTP ", "Xbox Live sign-in error (HTTP ") + xblRaw.StatusCode + "): " + Truncate(xblRaw.Body, 200));
            }

            IDictionary<string, object> xblResp = JsonUtil.ParseDict(xblRaw.Body);
            string xblToken = JsonUtil.GetStr(xblResp, "Token", "");
            string userHash = ParseXblUhsFromDict(xblResp);
            if (xblResp == null || string.IsNullOrEmpty(xblToken) || string.IsNullOrEmpty(userHash))
            {
                throw new Exception(Lang.T("Неверный ответ Xbox Live (отсутствует Token или uhs).", "Invalid Xbox Live response (missing Token or uhs)."));
            }

            // 2. XSTS Authorize
            Dictionary<string, object> xstsProps = new Dictionary<string, object>();
            xstsProps["SandboxId"] = "RETAIL";
            xstsProps["UserTokens"] = new string[] { xblToken };

            Dictionary<string, object> xstsReq = new Dictionary<string, object>();
            xstsReq["Properties"] = xstsProps;
            xstsReq["RelyingParty"] = "rp://api.minecraftservices.com/";
            xstsReq["TokenType"] = "JWT";

            RawHttpResult xstsRaw = await PostJsonRawAsync("https://xsts.auth.xboxlive.com/xsts/authorize", xstsReq, ct);
            if (!xstsRaw.IsSuccess)
            {
                throw new Exception(FormatXstsError(xstsRaw.Body));
            }

            IDictionary<string, object> xstsResp = JsonUtil.ParseDict(xstsRaw.Body);
            string xstsToken = JsonUtil.GetStr(xstsResp, "Token", "");
            if (xstsResp == null || string.IsNullOrEmpty(xstsToken))
            {
                throw new Exception(Lang.T("Неверный ответ XSTS (отсутствует Token).", "Invalid XSTS response (missing Token)."));
            }

            // 3. Minecraft login_with_xbox
            Dictionary<string, object> mcReq = new Dictionary<string, object>();
            mcReq["identityToken"] = "XBL3.0 x=" + userHash + ";" + xstsToken;

            RawHttpResult mcRaw = await PostJsonRawAsync("https://api.minecraftservices.com/authentication/login_with_xbox", mcReq, ct);
            if (!mcRaw.IsSuccess)
            {
                throw new Exception(Lang.T("Ошибка входа Minecraft Services (HTTP ", "Minecraft Services login error (HTTP ") + mcRaw.StatusCode + "): " + Truncate(mcRaw.Body, 200));
            }

            IDictionary<string, object> mcResp = JsonUtil.ParseDict(mcRaw.Body);
            string mcToken = JsonUtil.GetStr(mcResp, "access_token", "");
            if (mcResp == null || string.IsNullOrEmpty(mcToken))
            {
                throw new Exception(Lang.T("Неверный ответ Minecraft Services (нет access_token).", "Invalid Minecraft Services response (missing access_token)."));
            }

            int expiresIn = JsonUtil.GetInt(mcResp, "expires_in", 86400);
            long validForSec = Math.Max(60, (long)expiresIn - 300L);

            // 4. Fetch profile (confirms Minecraft Java ownership; ONLY HTTP 404 means no license!)
            using (HttpRequestMessage profMsg = new HttpRequestMessage(HttpMethod.Get, "https://api.minecraftservices.com/minecraft/profile"))
            {
                profMsg.Headers.TryAddWithoutValidation("Authorization", "Bearer " + mcToken);
                profMsg.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));

                using (HttpResponseMessage profResp = await Http.SendAsync(profMsg, ct))
                {
                    string profBody = await profResp.Content.ReadAsStringAsync();

                    AuthAccount acc = new AuthAccount();
                    acc.AccessToken = mcToken;
                    acc.RefreshToken = refreshToken;
                    acc.ExpiresUnix = GetUnixNow() + validForSec;

                    if (profResp.IsSuccessStatusCode)
                    {
                        IDictionary<string, object> prof = JsonUtil.ParseDict(profBody);
                        string id = JsonUtil.GetStr(prof, "id", "");
                        string name = JsonUtil.GetStr(prof, "name", "");
                        if (string.IsNullOrEmpty(id))
                        {
                            throw new Exception(Lang.T("Сервер Minecraft вернул пустой профиль.", "Minecraft server returned an empty profile."));
                        }
                        acc.HasJavaLicense = true;
                        acc.Uuid = id;
                        acc.Username = string.IsNullOrEmpty(name) ? "Player" : name;
                        return acc;
                    }

                    if (profResp.StatusCode == HttpStatusCode.NotFound)
                    {
                        acc.HasJavaLicense = false;
                        acc.Username = "NoLicense";
                        acc.Uuid = "";
                        return acc;
                    }

                    int code = (int)profResp.StatusCode;
                    if (code == 429)
                    {
                        throw new Exception(Lang.T(
                            "Слишком много запросов к Minecraft Services (HTTP 429). Подождите минуту и попробуйте снова.",
                            "Too many requests to Minecraft Services (HTTP 429). Wait a minute and try again."
                        ));
                    }
                    throw new Exception(Lang.T(
                        "Не удалось проверить профиль Minecraft (HTTP " + code + "). Попробуйте позже.",
                        "Failed to verify Minecraft profile (HTTP " + code + "). Please try again later."
                    ));
                }
            }
        }

        private class RawHttpResult
        {
            public bool IsSuccess;
            public int StatusCode;
            public string Body = "";
        }

        private static async Task<RawHttpResult> PostJsonRawAsync(string url, object payload, CancellationToken ct)
        {
            string body = JsonUtil.Serialize(payload);
            using (HttpRequestMessage req = new HttpRequestMessage(HttpMethod.Post, url))
            {
                req.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
                req.Content = new StringContent(body, Encoding.UTF8, "application/json");
                using (HttpResponseMessage resp = await Http.SendAsync(req, ct))
                {
                    RawHttpResult r = new RawHttpResult();
                    r.IsSuccess = resp.IsSuccessStatusCode;
                    r.StatusCode = (int)resp.StatusCode;
                    r.Body = await resp.Content.ReadAsStringAsync();
                    return r;
                }
            }
        }

        private static string Truncate(string text, int maxLen)
        {
            if (string.IsNullOrEmpty(text)) return "";
            if (text.Length <= maxLen) return text;
            return text.Substring(0, maxLen) + "...";
        }
    }
}
