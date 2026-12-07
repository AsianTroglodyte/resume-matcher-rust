param environment string
param allowedLocations array = ['eastus', 'centralus', 'westus', 'global']

// Built-in policy definitions:
// Allowed locations: e56962a6-4747-49cd-b67b-bf8b01975c4c
// Require a tag on resources: 871b6d14-10aa-478d-b590-94f262ecfa99

var requiredTags = ['Project', 'Environment', 'Owner', 'CostCenter']

resource allowedLocationsPolicy 'Microsoft.Authorization/policyAssignments@2023-04-01' = {
  name: 'pol-allowed-locs-${environment}'
  properties: {
    displayName: 'CPTR445 SEC-8: Restrict resource locations'
    policyDefinitionId: '/providers/Microsoft.Authorization/policyDefinitions/e56962a6-4747-49cd-b67b-bf8b01975c4c'
    enforcementMode: 'Default'
    parameters: {
      listOfAllowedLocations: {
        value: allowedLocations
      }
    }
  }
}

resource requireTagsPolicy 'Microsoft.Authorization/policyAssignments@2023-04-01' = [for tagName in requiredTags: {
  name: 'pol-req-tag-${toLower(tagName)}-${environment}'
  properties: {
    displayName: 'CPTR445 SEC-8: Require ${tagName} tag'
    policyDefinitionId: '/providers/Microsoft.Authorization/policyDefinitions/871b6d14-10aa-478d-b590-94f262ecfa99'
    enforcementMode: 'Default'
    parameters: {
      tagName: {
        value: tagName
      }
    }
  }
}]
