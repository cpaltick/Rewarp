# Gets the package the Microsoft Store installs, signed by Microsoft, for the
# release on GitHub: dist/Rewarp-Store-x64.msix.
#
#   powershell -ExecutionPolicy Bypass -File tools/store-signed.ps1 2.6.1 -Programs dist/programs
#
# -Programs is the folder with the two published programs. The package must have
# the very same ones inside.
param([Parameter(Mandatory)][string]$Version, [Parameter(Mandatory)][string]$Programs)
$ErrorActionPreference = "Stop"
# Its bar makes downloads many times slower.
$ProgressPreference = "SilentlyContinue"
Set-Location (Split-Path $PSScriptRoot)

$catalog = "https://displaycatalog.mp.microsoft.com/v7.0/products/9PHSC4N4824L?market=US&languages=en-us"
$known = (Invoke-RestMethod $catalog -TimeoutSec 60).Product.DisplaySkuAvailabilities.Sku.Properties.Packages |
    Where-Object PackageFullName -like "reqon.Rewarp_$Version.0_x64__*" | Select-Object -First 1
if (-not $known) { throw "The Microsoft Store does not have Rewarp $Version yet." }

# Windows gets the packages of the Store from its update service. It is asked in
# the same way here, for a PC with Windows 11.
$service = "https://fe3cr.delivery.mp.microsoft.com/ClientWebService/client.asmx"
$names = "http://www.microsoft.com/SoftwareDistribution/Server/ClientWebService"
$device = "E:BranchReadinessLevel=CB&amp;CurrentBranch=ge_release&amp;FlightRing=Retail&amp;InstallLanguage=en-US&amp;OSUILocale=en-US&amp;InstallationType=Client&amp;OSSkuId=48&amp;App=WU&amp;OSArchitecture=AMD64&amp;IsFlightingEnabled=0&amp;TelemetryLevel=1&amp;OSVersion=10.0.26100.1&amp;DeviceFamily=Windows.Desktop"

function Invoke-Service([string]$action, [string]$question, [string]$to = $service) {
    $now = [DateTime]::UtcNow
    $from, $until = $now, $now.AddMinutes(5) | ForEach-Object { $_.ToString("yyyy-MM-ddTHH:mm:ssZ") }
    $wss = "http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity"
    $body = "<s:Envelope xmlns:a=`"http://www.w3.org/2005/08/addressing`" xmlns:s=`"http://www.w3.org/2003/05/soap-envelope`"><s:Header>" +
        "<a:Action s:mustUnderstand=`"1`">$names/$action</a:Action><a:MessageID>urn:uuid:$([guid]::NewGuid())</a:MessageID><a:To s:mustUnderstand=`"1`">$to</a:To>" +
        "<o:Security s:mustUnderstand=`"1`" xmlns:o=`"$wss-secext-1.0.xsd`"><Timestamp xmlns=`"$wss-utility-1.0.xsd`"><Created>$from</Created><Expires>$until</Expires></Timestamp>" +
        "<t:WindowsUpdateTicketsToken u:id=`"ClientMSA`" xmlns:u=`"$wss-utility-1.0.xsd`" xmlns:t=`"http://schemas.microsoft.com/msus/2014/10/WindowsUpdateAuthorization`">" +
        "<TicketType Name=`"AAD`" Version=`"1.0`" Policy=`"MBI_SSL`"></TicketType></t:WindowsUpdateTicketsToken></o:Security></s:Header><s:Body>$question</s:Body></s:Envelope>"
    $answer = Invoke-WebRequest $to -Method Post -ContentType "application/soap+xml; charset=utf-8" -Body $body -UseBasicParsing -TimeoutSec 60
    ([xml]$answer.Content).Envelope.Body
}
# Parts of the answers are XML as text, without one element around it.
function Read-Part([string]$text) { ([xml]"<part>$text</part>").part }

$cookie = (Invoke-Service GetCookie ("<GetCookie xmlns=`"$names`"><oldCookie/><lastChange>2015-10-21T17:01:07Z</lastChange>" +
    "<currentTime>$([DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ"))</currentTime><protocolVersion>1.40</protocolVersion></GetCookie>")).GetCookieResponse.GetCookieResult
# Parts of Windows that such a PC has. Without them it is offered those first.
$has = 1, 2, 3, 11, 19, 544, 549, 2359974, 2359977, 5169044, 8788830, 23110993, 23110994, 54341900, 54343656, 59830006, 59830007, 59830008,
    60484010, 62450018, 62450019, 62450020, 66027979, 66053150, 97657898, 98822896, 98959022, 98959023, 98959024, 98959025, 98959026, 104433538,
    104900364, 105489019, 117765322, 129905029, 130040031, 132387090, 132393049, 133399034, 138537048, 140377312, 143747671, 158941041, 158941042,
    158941043, 158941044, 159123858, 159130928, 164836897, 164847386, 164848327, 164852241, 164852246, 164852252, 164852253
$offers = (Invoke-Service SyncUpdates ("<SyncUpdates xmlns=`"$names`"><cookie><Expiration>$($cookie.Expiration)</Expiration><EncryptedData>$($cookie.EncryptedData)</EncryptedData></cookie>" +
    "<parameters><ExpressQuery>false</ExpressQuery><InstalledNonLeafUpdateIDs>$(-join ($has | ForEach-Object { "<int>$_</int>" }))</InstalledNonLeafUpdateIDs><OtherCachedUpdateIDs/>" +
    "<SkipSoftwareSync>false</SkipSoftwareSync><NeedTwoGroupOutOfScopeUpdates>true</NeedTwoGroupOutOfScopeUpdates>" +
    "<FilterAppCategoryIds><CategoryIdentifier><Id>$($known.FulfillmentData.WuCategoryId)</Id></CategoryIdentifier></FilterAppCategoryIds>" +
    "<TreatAppCategoryIdsAsInstalled>true</TreatAppCategoryIdsAsInstalled><AlsoPerformRegularSync>false</AlsoPerformRegularSync><ComputerSpec/>" +
    "<ExtendedUpdateInfoParameters><XmlUpdateFragmentTypes><XmlUpdateFragmentType>Extended</XmlUpdateFragmentType></XmlUpdateFragmentTypes><Locales><string>en-US</string></Locales></ExtendedUpdateInfoParameters>" +
    "<ClientPreferredLanguages><string>en-US</string></ClientPreferredLanguages><ProductsParameters><SyncCurrentVersionOnly>false</SyncCurrentVersionOnly>" +
    "<DeviceAttributes>$device</DeviceAttributes><CallerAttributes>Interactive=1;IsSeeker=0;</CallerAttributes><Products/></ProductsParameters></parameters></SyncUpdates>")).SyncUpdatesResponse.SyncUpdatesResult
$file = foreach ($offer in $offers.ExtendedUpdateInfo.Updates.Update) {
    (Read-Part $offer.Xml).SelectNodes(".//*[local-name()='File']") | Where-Object InstallerSpecificIdentifier -eq $known.PackageFullName |
        Select-Object @{ n = "Update"; e = { $offer.ID } }, Digest
}
if (-not $file) { throw "The update service does not have $($known.PackageFullName) yet." }
$update = (Read-Part ($offers.NewUpdates.UpdateInfo | Where-Object ID -eq $file.Update | Select-Object -First 1).Xml).UpdateIdentity
$places = (Invoke-Service GetExtendedUpdateInfo2 ("<GetExtendedUpdateInfo2 xmlns=`"$names`"><updateIDs><UpdateIdentity><UpdateID>$($update.UpdateID)</UpdateID>" +
    "<RevisionNumber>$($update.RevisionNumber)</RevisionNumber></UpdateIdentity></updateIDs><infoTypes><XmlUpdateFragmentType>FileUrl</XmlUpdateFragmentType></infoTypes>" +
    "<deviceAttributes>$device</deviceAttributes></GetExtendedUpdateInfo2>") "$service/secured").GetExtendedUpdateInfo2Response.GetExtendedUpdateInfo2Result.FileLocations.FileLocation
$place = $places | Where-Object FileDigest -eq $file.Digest | Select-Object -First 1

New-Item -ItemType Directory -Force dist | Out-Null
$package = Join-Path (Get-Location) "dist\Rewarp-Store-x64.msix"
Invoke-WebRequest $place.Url -OutFile $package -UseBasicParsing -TimeoutSec 300

# It came over a plain connection, so it only counts if it is what the Store says.
$is = [Convert]::FromBase64String($known.Hash)
if ((Get-FileHash $package -Algorithm SHA256).Hash -ne [BitConverter]::ToString($is).Replace("-", "")) { Remove-Item $package; throw "This is not the package of the Store." }
$signature = Get-AuthenticodeSignature $package
if ($signature.Status -ne "Valid" -or $signature.SignerCertificate.Issuer -notlike "CN=Microsoft Marketplace CA *") { throw "Microsoft has not signed it: $($signature.StatusMessage)" }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$inside = [IO.Compression.ZipFile]::OpenRead($package)
try {
    foreach ($program in "rewarp.exe", "rewarp-recorder.exe") {
        $stream = $inside.GetEntry($program).Open()
        $own = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
        $stream.Dispose()
        if ($own -ne (Get-FileHash (Join-Path $Programs $program) -Algorithm SHA256).Hash) { throw "$program in the package is not the published one." }
    }
} finally { $inside.Dispose() }
"$package, version $Version, $([math]::Round((Get-Item $package).Length / 1MB, 1)) MB, signed by Microsoft, with the published programs"
